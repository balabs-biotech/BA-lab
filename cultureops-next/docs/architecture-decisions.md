# Décisions d'architecture — CultureOps Next

Statut : décisions de fond adoptées ; choix d'hébergement et de synchronisation encore ouverts.

## ADR-001 — Rust est le noyau métier canonique

**Décision**

Les règles métier déterministes appartiennent aux crates Rust de CultureOps. Les interfaces et les services ne réimplémentent pas les invariants.

**Conséquences**

- Le noyau ne dépend pas du DOM, d'un framework UI, d'un SDK Supabase, d'un réseau ou d'un système de fichiers.
- Les entrées externes sont validées et converties en types de domaine aux frontières.
- Les erreurs du domaine sont typées ; chaque adaptateur décide comment les présenter ou les transporter.
- Les règles métier sont testées en Rust avant la construction des écrans qui les utilisent.

## ADR-002 — Séparer le noyau Rust des runtimes

Le crate commence comme bibliothèque Rust pure, testable nativement. Les plateformes de lancement sont désormais fixées par ADR-005 : Android natif et web dans un navigateur.

Les modes d'intégration restent à choisir et à prototyper : liaison de la bibliothèque Rust dans Android, compilation WebAssembly ou autre passerelle pour le navigateur, et éventuel service serveur si un besoin le justifie. Le noyau ne doit pas dépendre de ces choix.

Aucun framework d'interface ni runtime n'est imposé par le noyau. Le PC natif est reporté à une phase ultérieure.

## ADR-003 — Séparer vérité métier, cache local et archives

- Le projet Supabase existant reste le backend partagé pour l'identité, les organisations, les permissions et les données synchronisées.
- Le stockage local sur l'appareil est une capacité d'infrastructure destinée au cache et au travail hors ligne ; il ne devient pas une seconde vérité concurrente.

### Concrètement : où résident les données locales ?

Le terme « stockage local » désigne une base de données privée à l'installation de CultureOps, sur l'appareil de l'utilisateur. Il ne désigne ni Notion, ni un dossier partagé, ni le stockage du serveur.

Les moteurs locaux sont décidés par plateforme dans l'ADR-005 :

- **Android natif :** SQLite, dans le répertoire privé de données de l'application, géré par le système d'exploitation.
- **Application web dans un navigateur :** IndexedDB, dans l'espace de stockage du navigateur pour l'origine du site CultureOps. Les données restent sur cet appareil et dans ce profil de navigateur ; elles ne sont pas placées dans le simple localStorage, qui n'est pas adapté à une base métier.
- **Isolation des files locales :** chaque opération en attente reste liée au couple utilisateur + organisation qui l'a créée. Un changement de compte ou d'organisation sélectionne un autre scope ; il ne réécrit jamais les opérations existantes. La reconnexion ne reprend une file que si l'identité authentifiée correspond exactement au scope de cette file et si le serveur autorise encore l'action.
- **PC natif ultérieur :** SQLite, dans le répertoire privé de données de l'application.

Le choix des moteurs est donc arrêté pour les plateformes cibles. En revanche, leurs adaptateurs ne sont pas encore implémentés. Le noyau Rust ne dépend d'aucun de ces moteurs ; des adaptateurs d'infrastructure distincts les implémenteront.

Au démarrage, cette base locale ne contiendrait que des données métier structurées : identifiants, fiches de cultures, souches, lots, mouvements et réservations de stock, protocoles, expériences, observations, mesures, événements et état de synchronisation. Les photos et vidéos sont hors périmètre initial ; elles ne doivent pas être intégrées implicitement à cette base.

La base locale sert à accélérer l'affichage, permettre une partie du travail sans réseau et conserver temporairement les changements à synchroniser. Pour les données partagées entre appareils ou utilisateurs, Supabase reste la source partagée. La synchronisation doit gérer les doublons, les conflits, les suppressions, les reprises et l'isolation par utilisateur/organisation. Le partitionnement local utilise toujours le couple **utilisateur + organisation active** : deux utilisateurs d'un même appareil, ou un utilisateur travaillant dans deux organisations, ne partagent pas le même espace local. Un changement de compte ou d'organisation sélectionne un autre espace ; il ne réaffecte pas les données existantes. Une copie locale ne donne jamais à elle seule le droit d'accéder aux données d'une organisation.

- La synchronisation devra expliciter l'identité des opérations, l'idempotence, les conflits, les reprises et la suppression.
- Notion peut servir de couche documentaire ou d'archive d'historiques destinés à être consultés, mais ne doit pas devenir une base transactionnelle ni remplacer les données structurées.
- Aucun de ces flux n'est activé avant une décision dédiée sur les données conservées, leur durée de vie et les règles de synchronisation.

## ADR-004 — Autorisation et isolation organisationnelle

Le noyau Rust valide la cohérence métier ; il ne remplace pas l'autorisation serveur. Le contrat `AuthorizationPort` exige une décision explicite pour les opérations protégées. Une décision de refus ou une erreur d'autorisation bloque l'opération. Supabase Auth et RLS restent responsables de l'accès aux données partagées et constituent une défense obligatoire côté serveur. Un identifiant d'organisation fourni par l'interface n'est jamais une preuve d'autorisation.

Le contrat `ApplicationContext` transporte trois identifiants opaques validés : utilisateur, organisation active et requête. Il sert à contextualiser et corréler un appel applicatif. Il doit être construit à partir d'une identité vérifiée par l'adaptateur ; sa présence ne prouve ni l'appartenance à l'organisation ni les permissions. Le noyau ne réalise aucune vérification d'accès et ne fait confiance à aucun identifiant d'organisation fourni directement par l'interface.

## Frontières métier prévues

Ces frontières sont des modules logiques, pas une obligation de créer immédiatement une crate par module.

1. **Identity context** — utilisateur, organisation active et capacités exposées par l'adaptateur.
2. **Biological materials** — espèces, souches, matériels, états et générations.
3. **Cultures and lineage** — cultures, relations parent/enfant, provenance et transferts.
4. **Production** — lots, étapes, entrées, sorties et contrôles qualité.
5. **Experiments** — expériences, unités expérimentales, traitements, répétitions et protocoles.
6. **Scientific records** — événements, observations, mesures, variables et unités.
7. **Operations** — tâches, stocks, maintenance et suivi opérationnel.
8. **Interchange** — validation, import/export, BAL-JSON et synchronisation.

## Ordre de construction

1. Types fondamentaux et invariants du domaine.
2. Relations biologiques et traçabilité.
3. Expériences, protocoles et enregistrements scientifiques.
4. Contrats d'application indépendants du stockage.
5. Adaptateurs Supabase et stockage local avec tests de frontière.
6. Intégration du noyau au runtime choisi.
7. Interface construite autour des cas d'utilisation réels.
8. Tests d'intégration, sécurité, synchronisation et parcours utilisateurs.

Un module n'est pas terminé parce que ses types compilent : il doit avoir ses invariants, ses tests, ses erreurs et des contrats documentés.

## ADR-005 — Plateformes de lancement : Android natif et web

**Décision**

Le lancement vise deux versions utilisables :

1. **Android natif**, distribuée via Google Play.
2. **Web**, accessible directement dans un navigateur sur ordinateur.

Une application PC native est reportée à une phase ultérieure, après stabilisation et validation des deux premières versions.

**Stockage local par plateforme**

- Android : SQLite dans le répertoire privé de l'application.
- Web : IndexedDB dans le stockage de l'origine CultureOps du navigateur.
- PC natif ultérieur : SQLite dans le répertoire privé de l'application.

Ces stockages sont des adaptateurs d'infrastructure distincts. Ils ne doivent contenir aucune règle métier propre à leur plateforme. Les mêmes invariants et cas d'utilisation sont portés par le noyau Rust.

**Conséquences techniques**

- Le choix du runtime doit permettre d'appeler le noyau Rust depuis Android natif et depuis le navigateur. La stratégie de compilation et de liaison (bibliothèque native Android et WebAssembly ou autre passerelle web) reste à comparer avant de choisir un framework.
- Le modèle de données et les contrats applicatifs ne doivent pas dépendre d'Android, d'IndexedDB, de SQLite ou d'un framework d'interface.
- Le PC natif ne doit pas imposer de travail de lancement supplémentaire maintenant ; il devra pouvoir réutiliser le noyau et, autant que possible, l'adaptateur SQLite Android.
- La distribution Play Store est un choix de distribution et d'adoption ; elle ne modifie ni l'identité métier ni les règles de facturation. Les abonnements et achats intégrés nécessiteront une décision dédiée, notamment sur la validation serveur des achats Google Play et les droits d'accès.

**Hors décision**

Le framework mobile, le framework web, le mécanisme exact de pont Rust ↔ Android, le mécanisme Rust ↔ navigateur, les règles de synchronisation et le fournisseur de paiement ne sont pas choisis par cet ADR.

## ADR-006 — Négociation explicite des capacités de synchronisation

**Décision**

Avant chaque session de synchronisation en ligne, le client découvre les capacités du serveur et sélectionne une version exacte commune du protocole, un schéma de payload déjà associé à chaque opération en attente et un couple digest/canonicalisation pris en charge. La négociation ne constitue jamais une autorisation d'accès.

**Conséquences**

- Le serveur publie uniquement les versions, schémas, algorithmes et limites réellement supportés par le déploiement actif.
- Les limites de taille et de nombre d'opérations sont de la configuration serveur publiée, pas des constantes universelles du noyau Rust.
- Une opération de l'outbox conserve son schéma, son contenu, son digest et son identifiant d'origine après une mise à jour de l'application.
- Une opération dont le schéma n'est plus accepté reste conservée et bloquée jusqu'à une politique explicite de migration ou de remplacement ; aucune conversion silencieuse n'est permise.
- En absence de version commune ou de document de capacité valide, le client suspend la livraison sans supprimer le travail local. La création locale peut continuer si les validations métier locales sont satisfaites.
- Après négociation, le serveur authentifie, autorise et valide chaque opération indépendamment. Les capacités annoncées ne sont ni un jeton ni une réservation de permission.
- Pendant un déploiement progressif, le document de capacité expose l'intersection sûre des capacités de toutes les instances pouvant recevoir les requêtes.

**Contrat détaillé**

Les champs, l'algorithme de sélection, les règles de limites et les tests d'acceptation sont définis dans [le contrat de capacités de synchronisation](sync-capability-contract.md). Les résultats métier, reçus et règles de livraison partielle restent définis dans [le contrat de réponse de synchronisation](sync-response-contract.md).

## ADR-007 — Identité immuable des payloads de synchronisation

**Décision**

Une opération d'outbox conserve de sa création jusqu'à sa résolution son scope, son identifiant, son type de payload, sa version de schéma, sa représentation canonique et son digest. Une migration de stockage local ne modifie pas cette identité. Une lecture compatible peut produire une projection mémoire actuelle, mais ne réécrit jamais le payload historique.

Si le serveur ne prend plus en charge le schéma historique, l'opération reste conservée et bloquée. Toute traduction nécessaire crée une nouvelle opération, avec un nouvel identifiant, une relation durable vers l'original et une transaction atomique de remplacement/résolution. Aucune migration automatique n'est autorisée par cet ADR.

**État de l'implémentation**

Le noyau Rust et SQLite v6 prennent désormais en charge les métadonnées immuables pour les opérations créées explicitement comme versionnées ; les lignes historiques de v5 sont conservées avec des métadonnées NULL et restent legacy/unknown. Les appels utilisant le constructeur historique restent non versionnés et l'outbox IndexedDB ainsi que la vérification du digest par rapport aux octets canoniques restent à réaliser. La négociation multi-version ne doit pas être activée avant la fermeture de ces écarts.

**Contrat détaillé**

Les trois domaines de version, les règles de lecture, de remplacement et les critères de migration SQLite/IndexedDB sont définis dans [le contrat d'évolution des payloads](sync-payload-evolution-contract.md).
