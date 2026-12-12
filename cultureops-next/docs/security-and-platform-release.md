# Sécurité et préparation des plateformes — CultureOps Next

Statut : exigences d'architecture adoptées ; implémentation et validation de publication à réaliser.

Ce document fixe les contrôles qui doivent être intégrés pendant le développement, et non ajoutés juste avant la mise en ligne.

## 1. Modèle de sécurité

### Identité et autorisation

- L'authentification est réalisée par l'adaptateur d'identité et le backend partagé. Le noyau Rust ne décode pas de jeton et ne traite pas un identifiant transmis par l'interface comme une preuve d'identité.
- `ApplicationContext` est construit uniquement à partir d'une identité vérifiée. Il transporte utilisateur, organisation active et identifiant de requête, mais n'accorde aucun droit.
- Toute lecture ou écriture protégée doit passer par `execute_authorized` dans le noyau Rust : cette fonction ouvre la transaction, appelle `AuthorizationPort`, n'exécute la commande qu'après un `Allowed` explicite et ne valide la transaction qu'après le succès de la commande.
- Un refus ou une erreur d'autorisation empêche l'exécution de la commande et le commit. Une erreur métier empêche également le commit ; l'adaptateur doit annuler toute transaction non validée à sa fermeture.
- Les ports métier et les adaptateurs distants doivent être appelés depuis ce parcours protégé, et non exposés directement à l'interface. L'ajout de cette garde ne dispense jamais les adaptateurs ni Supabase RLS de leurs propres contrôles.
- Une réponse `Denied`, une erreur d'autorisation, une indisponibilité du service d'identité ou un contexte incomplet bloque l'opération : comportement fermé par défaut.
- `SessionAuthenticationPort::authenticate` définit le point de validation de session au début de chaque requête. Par défaut, expiration ou révocation après ce point ne rétroagit pas sur une opération déjà admise ; le port actuel ne maintient pas de verrou de session jusqu'au commit.
- Une révocation stricte en cours de requête exige une garantie propre à l'adaptateur, coordonnée avec la transaction protégée (par exemple verrouillage de la ligne de session/version ou vérification d'un epoch sous isolation sérialisable). Sans cette garantie, annoncer explicitement la sémantique de snapshot au début de requête.
- L'organisation active est redérivée depuis l'état vérifié de session/appartenance à chaque requête. Un changement d'organisation côté client impose un nouveau contexte authentifié ; un ancien `ApplicationContext` ou le scope local ne donne aucun droit.
- Une session expirée/révoquée avant le point de validation bloque la requête. Si la révocation et l'opération sont concurrentes après ce point, appliquer l'ordre transactionnel documenté pour les permissions ; ne pas prétendre annuler rétroactivement une opération déjà sérialisée.
- Les permissions effectives sont obtenues depuis les données d'appartenance et de rôle côté serveur. Aucun rôle ou booléen `is_admin` envoyé par le client n'est fiable.
- Supabase RLS reste obligatoire pour toutes les tables exposées. Les politiques doivent vérifier l'utilisateur authentifié, l'appartenance à l'organisation et l'action permise. Les contrôles de l'application ne remplacent jamais RLS.
- Les opérations sensibles vérifient l'autorisation au plus près de la lecture/écriture et, lorsque possible, dans la même transaction afin de réduire les fenêtres TOCTOU.
- Une transaction commune ne suffit pas à elle seule contre une révocation concurrente : l'adaptateur doit garantir que la décision reste valide jusqu'au commit, par verrouillage des lignes d'appartenance/permissions pertinentes ou par une stratégie sérialisable qui détecte et annule les courses. Le choix doit être vérifié sur le moteur réel.
- L'ordre de concurrence est explicite : si la révocation est sérialisée avant l'opération, celle-ci est refusée ; si l'opération obtient le verrou ou gagne la sérialisation en premier, elle peut terminer avant la révocation. Ne pas promettre une révocation instantanée sans garantie transactionnelle correspondante.
- Le contrôle d'autorisation doit aussi s'appliquer aux relectures idempotentes : un reçu déjà existant ne contourne jamais une permission actuellement révoquée. L'identité et l'organisation du reçu doivent correspondre au contexte authentifié avant de le retourner.
- Les tests d'intégration doivent faire courir une écriture protégée et une révocation concurrente dans des transactions séparées, dans les deux ordres. Ils vérifient qu'aucune opération ne passe après une révocation qui a gagné l'ordre de sérialisation, et qu'aucune lecture de reçu ne traverse le périmètre utilisateur/organisation.

### Protection des données et sessions

- Aucun secret serveur, clé service-role Supabase, clé privée de signature ou secret d'administration ne doit être embarqué dans l'application Android ou le bundle web.
- Les jetons de session ne sont jamais écrits dans des journaux, rapports d'erreur ou paramètres d'URL.
- Android : les secrets de session persistants utilisent un stockage protégé par Android Keystore via un adaptateur éprouvé. Ne pas conserver de jeton dans les préférences en clair.
- Web : utiliser les mécanismes de session recommandés par le fournisseur d'identité, réduire l'exposition aux scripts, appliquer une politique CSP stricte et éviter les jetons accessibles inutilement au JavaScript.
- Les données locales sont partitionnées par utilisateur + organisation. À la déconnexion, changement de compte ou révocation, bloquer immédiatement les opérations de l'ancien contexte et appliquer une politique explicite de purge ou de conservation du cache.

#### Transitions d'identité et file locale

Le scheduler de synchronisation doit traiter le contexte actif comme un couple immuable `(authenticated_user_id, active_organization_id)` pour toute exécution. Il ne doit jamais lire une file d'un scope puis envoyer ses opérations avec les identifiants ou la session d'un autre scope.

| Événement | Comportement obligatoire | État de l'outbox |
|---|---|---|
| Déconnexion | Arrêter les nouveaux envois, annuler les tâches non commencées, invalider le contexte en mémoire et masquer les données de l'ancien compte | Conservée dans son scope ; aucun transfert ni suppression implicite |
| Changement de compte | Terminer/annuler le cycle de sync précédent, authentifier le nouveau compte, ouvrir uniquement son scope | Les opérations de l'ancien compte restent en attente dans l'ancien scope |
| Changement d'organisation | Revalider l'appartenance et construire un nouveau contexte ; ne jamais changer le scope d'une opération existante | Les opérations de l'ancienne organisation sont mises en pause, pas réaffectées |
| Session expirée ou révoquée | Arrêter les envois et demander une réauthentification ou signaler l'accès refusé | Opérations conservées ; aucune relance sous une autre session ou identité |
| Accès à l'organisation retiré | Ne plus synchroniser ce scope ; conserver une trace locale isolée jusqu'à décision explicite de l'utilisateur/politique | Pas de migration automatique vers une organisation encore accessible |
| Reconnexion | Comparer le scope authentifié au scope de la file avant tout envoi | Reprise uniquement pour un scope identique et toujours autorisé côté serveur |

Règles complémentaires :

- Une tâche de synchronisation capture le scope authentifié au démarrage ; elle doit vérifier qu'il est toujours le scope actif avant chaque nouvelle requête et ne peut pas substituer une session plus récente à mi-parcours.
- Un changement de compte ou d'organisation invalide les vues et commandes en mémoire de l'ancien contexte. L'accès hors ligne éventuel doit être une décision produit distincte avec un mécanisme local explicite ; le cache seul n'autorise jamais l'accès.
- Une opération en attente conserve son utilisateur, son organisation, son identifiant et son payload d'origine. Il est interdit de « déplacer » une opération vers une autre organisation en modifiant uniquement son scope.
- Si l'utilisateur veut réellement reproduire une action dans une autre organisation, il s'agit d'une nouvelle commande, validée dans le nouveau contexte et dotée d'un nouvel identifiant ; ce n'est pas une reprise ou un retry de l'ancienne opération.
- Une opération conflictuelle résolue par remplacement conserve le lien vers le conflit d'origine et utilise un nouvel identifiant, dans le même scope. Une résolution ne peut pas servir à contourner un changement d'appartenance.
- La purge locale, l'export et la conservation après déconnexion/révocation sont des décisions de rétention séparées. Ne pas supprimer silencieusement une outbox non synchronisée au moment de la déconnexion.
- Le cache local n'est jamais une autorité d'accès : les droits sont revalidés côté serveur lors de la synchronisation et de chaque opération distante.
- Chiffrement en transit obligatoire (TLS). La stratégie de chiffrement au repos doit être décidée et vérifiée par plateforme avant les données sensibles de production ; ne pas inventer une protection que le moteur de stockage ne fournit pas.
- Les journaux d'audit enregistrent les événements utiles (acteur, organisation, action, ressource, résultat, horodatage, identifiant de requête) sans enregistrer de secrets ni de données biologiques superflues.

### Synchronisation et intégrité

- Le contrat Rust `IdempotentSyncApplyPort` lie chaque opération à un scope utilisateur + organisation, un identifiant stable et une empreinte SHA-256 du payload canonique/versionné.
- Le calcul de l'empreinte relève de l'adaptateur à partir d'une représentation canonique déterministe ; le digest n'est ni un jeton d'authentification ni une preuve d'autorisation.
- Même scope + même identifiant + même digest : retourner le reçu existant sans réappliquer l'opération.
- Même scope + même identifiant + digest différent : retourner `PayloadMismatch`, sans écraser le reçu initial ni appliquer de changement.
- L'adaptateur doit appliquer autorisation, vérification du doublon, écritures métier et enregistrement du reçu dans une transaction atomique. Une contrainte d'unicité ou primitive sérialisable doit protéger les livraisons concurrentes.
- L'autorisation et le scope sont vérifiés côté serveur à chaque réception, même si l'opération vient d'un outbox local auparavant autorisé.
- Les conflits, révocations et suppressions ne doivent pas être relancés automatiquement sans règle explicite.
- Une réponse réseau perdue ou un timeout après l'envoi ne prouve ni commit ni rollback. Le client conserve l'opération et rejoue strictement le même `operation_id`, le même scope et le même payload/digest ; le serveur doit retourner le reçu original si le commit a eu lieu.
- Un retry après résultat de commit incertain ne crée jamais un nouvel identifiant d'opération. Un nouvel identifiant est réservé à une nouvelle commande ou à une résolution explicite de conflit, pas à la répétition d'un transport incertain.
- Les écritures multi-objets doivent être atomiques. Les transitions de stock et de production doivent préserver les invariants du noyau Rust.

## 2. Android natif — publication Google Play

La version Android doit être un véritable paquet applicatif Android, pas simplement un site web affiché dans une WebView.

### Construction et identité du paquet

- Définir un identifiant d'application Android stable et unique (`applicationId`) avant les premiers tests de publication.
- Produire un Android App Bundle (`.aab`) pour les pistes Google Play ; conserver les builds de développement séparés des builds de production.
- Configurer une signature de release et Play App Signing. La clé d'upload et les secrets de signature ne sont jamais committés dans Git.
- Définir les variantes debug/release, les numéros de version monotones et un processus reproductible de build.
- Intégrer le noyau Rust comme bibliothèque native au travers d'un adaptateur Android. Le choix JNI/UniFFI ou d'une autre liaison reste à prototyper ; il ne doit pas déplacer les règles métier hors de Rust.
- Utiliser SQLite dans le répertoire privé de l'application. Les sauvegardes Android, la restauration, la purge et les migrations locales doivent être explicitement testées.

### Sécurité et conformité de publication

- Revalider la version Android cible exigée par Google Play au moment de chaque publication ; ne pas figer une valeur de target SDK dans ce document.
- Déclarer uniquement les permissions Android strictement nécessaires. Une fonctionnalité ne doit pas demander l'accès caméra, microphone, localisation ou fichiers si elle n'en a pas besoin.
- Fournir une politique de confidentialité publique, cohérente avec les données réellement collectées et les SDK réellement intégrés.
- Compléter la fiche Data safety, la classification de contenu, les informations de contact et les instructions d'accès à l'application pour les réviseurs.
- Si l'application permet la création d'un compte, prévoir le parcours de demande de suppression du compte et les obligations correspondantes dans Google Play.
- Tester les parcours de connexion, déconnexion, révocation de session, changement d'organisation, export/suppression de données et synchronisation hors ligne.
- Les achats ou abonnements Google Play, s'ils sont retenus, doivent être vérifiés côté serveur. Un état d'abonnement envoyé par le client ne donne pas accès à une fonctionnalité payante.
- Utiliser les pistes internes et fermées avant la production. Vérifier installation, mise à jour, migration locale, restauration, compatibilité des appareils et comportement sans réseau.

### Fiche Play Store

Préparer les éléments éditoriaux avant la publication :
- nom et description courts/longs exacts ;
- icône d'application et visuels de présentation conformes aux dimensions Play Console en vigueur ;
- captures d'écran réelles des versions Android ;
- catégorie, coordonnées de support et politique de confidentialité ;
- notes de version et procédure de support ;
- compte de démonstration ou instructions d'accès pour la revue si des écrans sont protégés.

Aucune capture de prototype ne doit être présentée comme une fonctionnalité déjà livrée.

## 3. Web — navigateur sur PC

- Publier l'application sur une origine HTTPS contrôlée.
- Appliquer une Content Security Policy restrictive, les en-têtes de sécurité adaptés et une politique CORS limitée aux origines nécessaires.
- Valider toutes les entrées côté serveur et dans le noyau Rust ; l'interface ne constitue jamais une frontière de confiance.
- Utiliser IndexedDB pour les données structurées hors ligne. Ne pas y stocker de secret serveur.
- Prévoir une stratégie de session, d'expiration, de révocation, de déconnexion et de purge du cache.
- Traiter les données importées, les fichiers et les réponses distantes comme non fiables ; limiter les formats, tailles et volumes acceptés.
- Tester les navigateurs officiellement pris en charge, les migrations IndexedDB et la récupération après interruption de synchronisation.

## 4. PC natif — phase ultérieure

Le PC natif n'est pas une cible du premier lancement. Lorsqu'il sera engagé, il réutilisera le noyau Rust, un adaptateur SQLite et le modèle d'autorisation commun. Le paquet, la signature, le stockage des secrets et les mises à jour automatiques seront décidés selon le système d'exploitation retenu.

## 5. Portes de sortie avant publication

Une version ne peut être proposée à la production que lorsque les éléments applicables sont vérifiés :

1. tests Rust, formatage, Clippy et tests d'intégration des adaptateurs ;
2. tests négatifs d'autorisation : utilisateur étranger, organisation étrangère, rôle révoqué, session expirée, accès direct à une ressource non autorisée ;
3. tests RLS exécutés avec plusieurs utilisateurs et plusieurs organisations ;
4. tests de doublons et de concurrence sur les opérations idempotentes ;
5. vérification de l'absence de secrets dans les artefacts, dépôts, logs et bundles ;
6. tests de migration, sauvegarde/restauration et purge du stockage local ;
7. parcours de suppression de compte et de données, politique de confidentialité et déclarations de store cohérentes ;
8. tests sur appareils Android réels et navigateurs supportés ;
9. validation de la signature, du paquet AAB, des métadonnées Play Store et de la piste de test ;
10. revue de sécurité finale et plan de réponse aux incidents.

Une case non vérifiée reste ouverte. Un build réussi ne signifie pas à lui seul que l'application est prête pour Google Play.
