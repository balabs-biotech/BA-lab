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


## ADR-008 — Contextes métier strictement compartimentés

**Statut :** règle d'architecture obligatoire pour toute nouvelle fonctionnalité et toute extraction progressive du noyau actuel.

**Décision**

CultureOps est une seule application composée de contextes métier autonomes. La mycologie, le laboratoire et Green Tech ne sont ni trois noms pour les mêmes données, ni trois sous-écrans d'un modèle métier commun. Chacun possède son vocabulaire, ses invariants, ses cas d'utilisation, ses contrats et la responsabilité de ses données.

### 1. Mycologie — domaine biologique

Responsabilité exclusive :
- taxonomie utile à l'application, espèces, souches et identités biologiques ;
- cultures, générations, transferts, lignées et provenance biologique ;
- protocoles et observations strictement biologiques ;
- relations entre organismes, cultures et substrats lorsqu'elles expriment une règle biologique.

Ce contexte ne possède pas les stocks généraux du laboratoire, les opérations de maintenance, les données météo ou les traitements d'images satellite.

### 2. Laboratoire — domaine opérationnel et expérimental

Responsabilité exclusive :
- opérations de laboratoire, lots de fabrication et étapes de production ;
- matières, réactifs, consommables, lots fournisseurs, stocks, réservations et mouvements ;
- équipements, maintenance, contrôles qualité et traçabilité opératoire ;
- mesures instrumentales et expériences lorsqu'elles décrivent une procédure ou un résultat de laboratoire.

Le laboratoire peut référencer une souche ou une culture par un identifiant de référence, mais ne redéfinit pas leur identité biologique et ne devient pas propriétaire de leur filiation.

### 3. Green Tech — domaine environnemental et terrain

Responsabilité exclusive :
- parcelles, sites, emplacements terrain et observations environnementales ;
- données de capteurs, séries temporelles, météo et agroclimat ;
- données publiques et OSINT environnemental, provenance des sources et qualité des données ;
- imagerie satellite, catalogue de scènes, couverture nuageuse, indices dérivés et méthodes de calcul ;
- analyses et alertes environnementales.

Les estimations NASA POWER, les mesures de capteurs locaux et les observations dérivées de Sentinel-2 restent des types distincts. Green Tech ne modifie pas les fiches biologiques et ne devient pas le registre des cultures de laboratoire.

### Règles de dépendance non négociables

1. Un contexte est propriétaire de ses règles, types métier et données. Aucun autre contexte ne les modifie directement.
2. Les échanges inter-contextes passent par des contrats d'application ou des événements d'intégration versionnés. Pas d'import de modules internes, de requêtes SQL croisées ni de partage de tables privées.
3. Un contexte peut conserver un identifiant externe opaque et une projection minimale d'information reçue ; il ne copie pas le modèle complet du contexte propriétaire.
4. Le noyau partagé est limité aux capacités réellement transversales : identité et scope, autorisation, horodatage, unités/quantités génériques si elles restent neutres, audit et transport/synchronisation. Il ne doit pas devenir un « méga-domaine ».
5. Les adaptateurs (SQLite, IndexedDB, Supabase, API, satellite, capteurs) restent hors des domaines. Un adaptateur traduit un contrat ; il ne décide pas de la règle métier.
6. Une fonctionnalité qui touche plusieurs contextes doit déclarer explicitement son flux d'intégration, les données échangées, le propriétaire de chaque donnée et le comportement en cas d'échec partiel.
7. Les écrans peuvent présenter plusieurs contextes ensemble, mais cette composition UI ne fusionne jamais leurs modèles ni leurs autorisations.

### Structure cible des crates

Extraction progressive, sans déplacer massivement du code non testé :

- `cultureops-kernel` : primitives transversales minimales et contrats d'identité/sécurité.
- `cultureops-mycology` : modèle et services biologiques.
- `cultureops-laboratory` : production, stocks, équipements, opérations et expérimentation de laboratoire.
- `cultureops-green-tech` : environnement, terrain, données publiques/OSINT et télédétection.
- `cultureops-application` : orchestration des cas d'utilisation et contrats d'intégration entre contextes.
- `cultureops-storage-sqlite`, puis adaptateurs IndexedDB/Supabase : infrastructure, sans règles métier.

La structure actuelle du crate `cultureops-core` est une étape de transition, pas la cible finale. Les modules déjà présents ne sont pas considérés comme correctement compartimentés simplement parce qu'ils sont dans des fichiers distincts.

### Conditions avant d'extraire un contexte

- inventaire des types, invariants, ports, données et dépendances ;
- tests unitaires du domaine propriétaire ;
- contrats d'intégration explicites pour chaque dépendance externe ;
- tests interdisant les dépendances inverses et les accès directs aux données d'un autre contexte ;
- migration réversible et compatibilité des payloads de synchronisation ;
- aucun changement de schéma Supabase ni migration de données sans validation dédiée.

**Conséquence immédiate :** les nouveaux développements environnementaux et OSINT sont conçus dans Green Tech. Ils ne sont pas ajoutés aux types de mycologie ou de laboratoire. Les fonctionnalités historiques sont réutilisées derrière des adaptateurs Green Tech, sans réécriture prématurée des services existants.


**Cartographie des propriétaires :** voir [`domain-ownership-map.md`](architecture/domain-ownership-map.md) pour l'inventaire des types actuellement présents dans `cultureops-core`, leur propriétaire cible, les relations autorisées et les garde-fous d'extraction.


### Première extraction effective — Green Tech

Le crate `cultureops-green-tech` a été ajouté au workspace. Le modèle d'observation environnementale, les identifiants de site/observation, le contrat de requête avec validation de période, le port fournisseur et leurs tests résident dans ce crate, qui ne dépend pas de `cultureops-core`. Le crate transitoire `cultureops-core` dépend encore de Green Tech et ré-exporte ses types pour compatibilité. Le port de lecture transactionnel reste dans `cultureops-core` jusqu'à l'extraction de la couche application. Cette passerelle est provisoire et ne constitue pas le graphe de dépendances final.


## ADR-009 — Kernel neutre distinct des domaines métier

**Décision**

Les identifiants utilisateur/organisation/requête et le contexte vérifié d'une requête résident dans `cultureops-kernel`. Ce crate ne dépend d'aucun domaine métier, de la couche applicative, du stockage, du réseau ou d'un SDK fournisseur. Les enveloppes de commandes, handlers, transactions, ports d'application et orchestration restent dans la couche applicative, pas dans le kernel.

**État de migration**

`cultureops-kernel` est créé et ajouté au workspace. `cultureops-core` dépend du kernel et ré-exporte les types de contexte à travers son module de compatibilité `application_context`. Les tests de construction et de validation du contexte ont été déplacés avec les types ; les tests d'enveloppes de commandes restent dans `cultureops-core`. Le contrôle de dépendances CI vérifie maintenant les frontières du kernel et de Green Tech.

**Conséquences**

- Le kernel ne contient ni autorisation métier ni règles d'accès ; `ApplicationContext` identifie un scope, il ne confère aucun droit.
- Les ports transactionnels et `ApplicationUnitOfWork` seront déplacés dans `cultureops-application` lors de son extraction.
- Les domaines Mycologie, Laboratoire et Green Tech ne dépendent pas du crate applicatif.
- La façade `cultureops-core` est transitoire et sera retirée une fois les consommateurs migrés et les tests de frontières actifs.


## ADR-010 — Références inter-domaines opaques et versionnées

**Décision**

Le kernel expose `VersionedReference`, primitive neutre contenant uniquement une valeur opaque et une version de contrat strictement positive. Le kernel ne connaît ni le domaine cible, ni le type métier référencé, ni la façon de résoudre la référence. Le sens est donné par le champ du contrat propriétaire (par exemple `biological_target` dans un contrat Laboratoire) et par le contrat d'intégration versionné.

**Règles**

- Une référence n'est jamais une copie du modèle du domaine propriétaire.
- Le domaine consommateur conserve la référence sans interpréter l'identifiant interne.
- La résolution et les contrôles d'existence sont réalisés par un service applicatif ou un adaptateur autorisé, au moment de l'opération qui en a besoin.
- Une référence historique ne devient pas invalide simplement parce que le domaine propriétaire est temporairement indisponible.
- La version du contrat est explicite ; zéro et les identifiants vides sont rejetés. Les valeurs opaques ne sont ni normalisées ni réécrites.
- Les références ne confèrent aucun droit d'accès. L'autorisation est toujours vérifiée séparément.

**État**

`VersionedReference` et ses tests résident dans `cultureops-kernel`. La prochaine migration pourra remplacer les références spécifiques redondantes et introduire des champs de référence biologique dans les contrats Laboratoire, sans créer de dépendance Laboratoire → Mycology. Aucun schéma, donnée ou RLS Supabase n'est modifié par cette décision.

## ADR-011 — Décodage raster Sentinel-2 : séparation GeoTIFF / JPEG 2000

**Décision**

Le pipeline applicatif reste indépendant des bibliothèques de décodage. Les implémentations concrètes doivent produire des échantillons de réflectance row-major, le masque NoData et une grille CRS + affine vérifiée. Le traitement B04/B08 ne doit jamais apparier les pixels sur la seule base de leurs dimensions.

Les deux familles de fichiers suivent des chemins distincts :

- **GeoTIFF / COG** : lecteur TIFF/GeoTIFF capable de lire les bandes de stockage typées, les GeoKeys, l'EPSG, la transformation affine et les fenêtres. Les valeurs brutes doivent rester disponibles avant calibration.
- **JP2 / JPEG 2000** : décodeur de composantes numériques, sans passage par une image de visualisation 8 bits. La précision native des composantes, leur profondeur, leur signe, leurs dimensions et leur ordre doivent être conservés ou explicitement convertis sans perte pertinente avant calibration.

**Évaluation initiale des candidats**

- `geotiff-reader 0.8.1` expose les lectures de bandes typées, les fenêtres et les métadonnées géospatiales. Son arbre de dépendances doit toutefois être vérifié avant adoption : le couple `tiff-reader 0.8.1` / `ruzstd 0.8.1` est associé à l'avis RustSec RUSTSEC-2026-0344 si le chemin de décompression Zstandard vulnérable est activé. Cet avis décrit un risque de déni de service par allocation mémoire excessive et fixe le correctif de `ruzstd` à partir de 0.9.1. Aucun contournement par simple configuration n'est présumé sans vérification du graphe Cargo effectif.
- `hayro-jpeg2000 0.4.1` sait décoder JP2 et codestreams JPEG 2000. Son chemin de sortie bitmap 8 bits ne convient pas à la réflectance scientifique. Seul un chemin par composantes numériques peut être retenu, après validation de l'API exacte, de la précision et de fixtures Sentinel-2 réelles.
- La compatibilité Rust 1.77, Android et WebAssembly n'est pas encore établie pour ces candidats. Aucun de ces paquets n'est donc ajouté au workspace dans cette décision.

**Garde-fous avant intégration**

1. Vérifier le MSRV de chaque dépendance directe et transitive, ainsi que les features réellement activées.
2. Refuser les versions vulnérables et les codecs non nécessaires ; borner la mémoire décodée et les dimensions avant allocation.
3. Tester des fichiers B04/B08 JP2 réels avec valeurs 16 bits, NoData, dimensions, CRS et transformations connues.
4. Tester des GeoTIFF de stockage typé, bandes, compression et métadonnées géospatiales.
5. Vérifier explicitement que la calibration scale/offset n'est appliquée qu'une fois.
6. Exécuter les tests sur Rust 1.77, Android et WebAssembly avant de déclarer l'adaptateur prêt.

**État**

Le contrat d'entrée f32 du chemin de calibration STAC est préparé dans `StacRasterBandMetadata::calibrate_f32_samples`, avec test des valeurs représentant la plage 16 bits. Le décodeur de fichiers lui-même reste à intégrer. Aucun jalon GreenTech ou télédétection n'est gagné par cette étape.


## ADR-012 — Trois produits CultureOps autonomes sur un socle partagé

**Statut :** accepté — décision de périmètre produit et d'architecture, 21 décembre 2026.

### Décision

CultureOps est développé et distribué comme une famille de trois applications autonomes, et non comme une application unique à trois espaces :

1. **CultureOps Mycology** — produit destiné aux producteurs et opérateurs mycicoles.
2. **CultureOps Laboratory** — produit destiné aux laboratoires, équipes de recherche et activités de R&D.
3. **CultureOps GreenTech** — produit destiné aux acteurs agricoles, agronomiques et environnementaux.

Chaque produit possède sa propre identité applicative, son icône, son nom d'installation, son interface, sa navigation, son manifeste de capacités, ses versions et son cycle de publication. Les trois produits peuvent être installés, utilisés, présentés et commercialisés indépendamment. Aucun produit ne doit imposer l'installation des deux autres.

### Socle partagé

Les applications réutilisent le même dépôt et les mêmes composants techniques lorsque cela est pertinent :

- noyau et contrats Rust neutres ;
- crates métier indépendants et services applicatifs partagés ;
- bibliothèques UI et composants transverses, sans imposer une interface commune ;
- mécanismes de stockage local, synchronisation et gestion de session ;
- un projet Supabase partagé, avec séparation explicite des ressources, politiques RLS et permissions par produit/domaine.

Le partage du projet Supabase ne signifie pas que les trois produits partagent indistinctement leurs données. Chaque opération doit être autorisée dans son contexte et chaque table/ressource doit avoir un propriétaire métier identifié.

### Livraison

- Android : trois identifiants d'application distincts, trois icônes et trois fiches de distribution. Chaque binaire embarque uniquement les capacités et écrans nécessaires au produit correspondant, dans la mesure permise par les dépendances partagées.
- Web : trois applications ou points d'entrée déployables indépendamment, avec routes, configuration et présentation propres à chaque produit.
- Backend : services et infrastructure mutualisés, avec versionnement des contrats et compatibilité ascendante entre les clients publiés.
- Compte : identité et authentification communes possibles ; l'accès à un produit, ses données et ses fonctions reste contrôlé par des droits explicites.

### Contraintes d'architecture

1. Aucun crate métier ne dépend d'un autre domaine métier.
2. Les règles métier restent dans Rust ; les clients ne réimplémentent pas les invariants.
3. Une bibliothèque partagée ne doit pas forcer les trois produits à adopter la même navigation ou le même langage visuel.
4. Les migrations et contrats serveur doivent préserver la compatibilité des versions Android/Web encore supportées.
5. Le développement d'un produit ne doit pas rendre les deux autres obligatoires pour compiler, tester, installer ou publier le premier.
6. Les identifiants de package, schémas de configuration, permissions et capacités de chaque produit sont explicites et testés.
7. Le partage de compte ne donne jamais automatiquement accès aux données d'un autre domaine.

### Conséquences et migration

La structure actuelle des crates métier est conservée. Le chantier doit maintenant introduire les cibles de livraison produit et les frontières de configuration avant la conception détaillée des interfaces. Les plans d'extraction Mycology, Laboratory et GreenTech deviennent les fondations métier de trois produits, et non de simples onglets d'une application commune.

Aucune migration Supabase, modification de données utilisateur, publication Play Store ou déploiement Web n'est autorisé par cette décision seule. Ces opérations nécessiteront leurs propres contrats, tests et validations.
