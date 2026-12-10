# Contrat wire de synchronisation — dossier de décision

**Statut :** dossier de cadrage, non normatif. Aucun endpoint HTTP ni DTO JSON n'est approuvé par ce document.  
**Périmètre :** CultureOps Next, synchronisation hors ligne, branche `cultureops-next/rust-first`.  
**Référence domaine :** `cultureops-core/src/sync.rs` et `sync_capabilities.rs`.

## 1. Ce qui existe déjà dans le Core

Le contrat domaine fournit les invariants suivants :

- Identité stable d'opération : `SyncOperationId`. Le même identifiant doit survivre aux retries d'une même modification logique.
- Scope local : utilisateur et organisation sont vérifiés côté client. L'identité utilisateur n'est pas transportée dans l'enveloppe ; le serveur doit la dériver de la session authentifiée.
- Enveloppe : `SyncTransportEnvelope` contient version protocole, organisation, identifiant d'opération, type et version de schéma du payload, algorithme et règle de canonicalisation, révision attendue optionnelle, digest et octets canoniques exacts.
- Intégrité : le Core prend actuellement en charge SHA-256 et vérifie le digest sur les octets canoniques exacts. Un adaptateur ne doit pas re-sérialiser le payload.
- Capacités : `SyncCapabilityDocument` annonce les versions de protocole, schémas supportés, limites de taille/batch, couples digest/canonicalisation et fonctionnalités de réponse. Le document de capacités n'est ni une preuve d'identité ni une autorisation.
- Reçu : `SyncApplyReceipt` lie scope, identifiant d'opération, digest, révision serveur et date d'acquittement.
- Application serveur : `SyncApplyOutcome` distingue `Applied`, `AlreadyApplied` et `PayloadMismatch`. L'application et l'enregistrement de l'idempotence doivent être atomiques côté serveur.

## 2. Invariants obligatoires pour tout futur adaptateur

1. Authentifier chaque échange ; ne jamais accepter un identifiant utilisateur fourni par le client comme identité vérifiée.
2. Autoriser séparément l'accès à l'organisation demandée. L'organisation dans l'enveloppe est une portée demandée, pas un droit.
3. Vérifier la version de protocole, le type/version du payload et le couple digest/canonicalisation contre les capacités publiées.
4. Vérifier la limite de taille avant décodage coûteux, puis recalculer SHA-256 sur les octets canoniques reçus.
5. Appliquer une opération et mémoriser son résultat idempotent dans une même transaction serveur.
6. Pour une clé d'idempotence déjà connue : même digest = replay stable avec reçu cohérent ; digest différent = rejet de réutilisation d'identifiant, jamais une seconde application.
7. Le client ne persiste un succès local qu'après validation du reçu pour le scope, l'identifiant d'opération et le digest attendus.
8. Timeout, annulation, rupture réseau ou réponse illisible = résultat inconnu. Ne jamais les convertir en succès ou en rejet métier certain.
9. Une réponse tardive après expiration de lease ne doit pas acquitter localement une tentative qui n'est plus propriétaire du claim.
10. Les conflits, refus d'autorisation, rejets permanents et erreurs transitoires conservent leurs catégories métier ; un code HTTP seul ne doit pas être interprété sans corps validé.

## 3. Matrice de conformité à couvrir

| Scénario | Attendu côté adaptateur/serveur | Attendu côté runtime |
|---|---|---|
| Première application valide | Application atomique + reçu lié à l'opération et au digest | Persister l'acquittement après validation du reçu |
| Replay, même ID et même digest | Résultat idempotent stable, sans seconde mutation | Traiter le reçu validé comme succès déjà appliqué |
| Même ID, digest différent | Refus explicite de réutilisation d'identité | Ne jamais acquitter le payload local |
| Reçu avec mauvais scope, ID ou digest | Réponse considérée non fiable | Échec d'intégrité ; aucun acquittement |
| Révision attendue obsolète | Conflit métier structuré | Marquer en conflit ; pas de retry aveugle |
| Session expirée / autorisation révoquée | Résultat d'autorisation explicite | Ne pas persister un succès ; renouvellement de session hors du domaine sync |
| Schéma ou protocole non supporté | Rejet permanent explicite | Pas de retry inchangé sans mise à niveau |
| Limite de taille dépassée | Rejet avant application | Pas de retry automatique identique |
| Limitation de débit / indisponibilité temporaire | Résultat transitoire et délai minimum éventuel | Backoff local ; le hint serveur ne raccourcit jamais le délai local |
| JSON ou enveloppe mal formé(e) | Erreur de protocole, sans mutation | Résultat non acquitté ; journaliser sans exposer de secret |
| Variante de réponse inconnue | Échec de décodage fermé, jamais succès par défaut | Garder l'opération non acquittée et signaler incompatibilité |
| Statut HTTP et corps contradictoires | Réponse incohérente, à traiter comme erreur de protocole | Aucun acquittement ni transition métier déduite du statut seul |
| Timeout / annulation / réponse perdue | Issue serveur potentiellement inconnue | Conserver ID, digest et octets ; récupération/retry idempotent |
| Réponse après expiration du lease | Le serveur peut avoir appliqué ; le client ne doit pas usurper le claim expiré | Ignorer l'acquittement tardif pour cette lease ; relire l'état durable et réconcilier |

## 4. Décisions wire encore ouvertes

Les éléments suivants ne sont pas déductibles des types Rust et doivent être décidés avant toute implémentation :

- transport et versionnement exacts du contrat HTTP ;
- endpoint(s), méthodes et négociation des capacités ;
- noms et types des champs JSON, enveloppe et reçus ;
- représentation des 32 octets du digest (hexadécimal, Base64 ou autre) ;
- représentation des octets canoniques (JSON brut, Base64 ou autre) et règle de canonicalisation normative ;
- format des erreurs, identifiants de corrélation et politique de compatibilité des variantes inconnues ;
- mapping exhaustif entre statuts HTTP et variantes métier ;
- sémantique exacte du délai de retry et de l'en-tête éventuel ;
- authentification, renouvellement de session, autorisation organisationnelle et protection anti-rejeu ;
- modèle de transaction et contrainte d'unicité idempotente côté serveur ;
- comportement de batch, puisque le document de capacités sait décrire des limites mais le contrat d'échange batch n'est pas défini ici.

Aucun exemple JSON n'est fourni volontairement : en produire un maintenant figerait implicitement des noms de champs et des conventions non approuvés.

## 5. Ordre de réalisation proposé

1. Approuver le protocole et la canonicalisation, y compris la représentation des octets et du digest.
2. Définir des DTO wire versionnés dans une crate d'adaptation, hors du Core métier.
3. Écrire les tests de conformité à partir de la matrice ci-dessus avant l'implémentation du codec.
4. Implémenter le serveur idempotent avec transaction atomique et tests de concurrence/replay.
5. Implémenter séparément l'adaptateur Android et l'adaptateur Web sur le même contrat.
6. Ajouter les tests de timeout, annulation, lease expirée et réponse tardive.
7. Valider le workspace avec Rust stable et avec le MSRV déclaré (1.77).

## 6. Critère de sortie

Le dossier devient un contrat normatif seulement lorsque les décisions de la section 4 sont approuvées et que les tests de conformité décrivent sans ambiguïté les requêtes, réponses et effets transactionnels. Jusqu'à cette étape, aucun adaptateur ne doit prétendre être interopérable.

## 7. Incidence sur la progression

Ce dossier clarifie le périmètre et les tests à écrire, mais n'ajoute ni transport, ni serveur, ni intégration de plateforme. Il ne modifie donc aucun jalon de progression : synchronisation officielle **50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %**.


## 8. Validation documentaire du commit 9f8bf46 — 10 décembre 2026

- Le dossier de décision a été ajouté sur le commit `9f8bf464fb4304ec98b9451ef58034d61823d97d`.
- GitHub Actions **CultureOps Rust Core** : run `48228497938`, terminé avec succès.
- GitHub Actions **CI** : run `48228498014`, terminé avec succès.
- La PR #438 est toujours ouverte, en brouillon et non fusionnée au moment de cette vérification.
- Cette validation porte sur l'état de la branche et ses contrôles automatisés ; elle n'approuve aucune décision wire et ne valide aucun échange HTTP/JSON, serveur idempotent ou adaptateur de plateforme.
- Aucun jalon de progression n'est ajouté par cette documentation : synchronisation officielle **3/6 = 50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %**.
