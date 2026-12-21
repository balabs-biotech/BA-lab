# Architecture de livraison — famille de produits CultureOps

**Décision associée :** ADR-012 dans `docs/architecture-decisions.md`  
**Statut :** plan de migration accepté, 21 décembre 2026.  
**Principe :** trois applications installables et commercialisables séparément ; un socle technique commun.

## 1. Produits livrés

| Produit | Marché cible | Périmètre principal | Livraison |
|---|---|---|---|
| CultureOps Mycology | Producteurs et opérateurs mycicoles | Souches, cultures, lignées, substrats, cycles, récoltes, stocks et rendements | Android autonome + Web autonome |
| CultureOps Laboratory | Laboratoires, chercheurs, techniciens et R&D | Échantillons, protocoles, expériences, mesures, équipements, lots et formulation | Android autonome + Web autonome |
| CultureOps GreenTech | Agriculteurs, agronomes et bureaux d'études | Sites, capteurs, données environnementales, télédétection, NDVI et OSINT | Android autonome + Web autonome |

Chaque application possède son propre nom d'installation, icône, identifiant de package Android, identité de lancement, navigation, configuration de capacités, version et pipeline de publication. Les utilisateurs peuvent n'en installer qu'une.

## 1 bis. Inventaire de l'existant — réutiliser sans confondre ancien et Next

L'ancien client statique possède déjà trois pages d'entrée :
- `batch-tracker/mycology/index.html` avec `data-domain="mycology"` ;
- `batch-tracker/laboratory/index.html` avec `data-domain="laboratory"` ;
- `batch-tracker/green-tech/index.html` avec `data-domain="agronomy"`.

Ces pages fixent le domaine à l'entrée et réutilisent toutefois `workspace.html`, `tracker.css`, `tracker.js` et `workspace-entry.js`. Le README confirme que les données existantes restent organisation-scoped : aucune isolation base de données par workspace n'est acquise. Les tests de release vérifient certaines frontières de domaine côté client, mais cela ne remplace ni les politiques RLS ni une séparation serveur.

**Conséquence :** ces trois pages et leurs parcours métier sont des références fonctionnelles et des sources de migration. Elles ne sont pas comptées comme trois applications autonomes CultureOps Next, car elles ne possèdent pas encore leurs propres binaires Android, identifiants de package, icônes, bundles Web ni cycles de release. Ne pas déplacer ou supprimer le client historique avant que les parcours équivalents Next soient testés et acceptés.

## 2. Architecture technique cible

```
cultureops-next/
  crates/
    cultureops-kernel/                 # identités, contexte, contrats neutres
    cultureops-mycology/               # domaine Mycology
    cultureops-laboratory/             # domaine Laboratory
    cultureops-green-tech/             # domaine GreenTech
    cultureops-application/             # orchestration partagée
    cultureops-application-runtime/    # runtime applicatif
    cultureops-storage-sqlite/         # stockage local Android
    cultureops-sync-runtime/           # synchronisation hors ligne
    cultureops-supabase-adapter/       # backend partagé
  apps/
    android/
      app/mycology/                    # module Android installable indépendant
      app/laboratory/
      app/greentech/
      shared-shell/                    # Activity native commune
    web/
      mycology/                         # entrée Web indépendante
      laboratory/
      greentech/
      shared/                           # fondation CSS commune
  crates/
    cultureops-product-config/         # identité/capacités neutres des produits
    cultureops-product-runtime/        # garde-fou d'accès aux capacités
    cultureops-product-bridge/         # ABI C stable pour les shells natifs
```

Cette arborescence est une cible logique, pas une instruction de déplacer immédiatement les crates existants. Les répertoires clients seront introduits progressivement après inspection des outils de build déjà présents.

## 3. Frontières et mutualisation

### Propre à chaque produit
- Icône, nom, identifiant d'application et métadonnées de distribution.
- Shell visuel, navigation, onboarding et tableau de bord.
- Fonctionnalités activées, permissions demandées et parcours métier.
- Configuration, version de client et pipeline de publication.
- Documentation utilisateur et présentation commerciale.

### Partagé
- Kernel Rust et contrats neutres.
- Services métier et orchestration sans dépendance circulaire entre domaines.
- Authentification/identité, transport réseau et primitives de synchronisation.
- SQLite et IndexedDB comme adaptateurs de persistance locale.
- Projet Supabase commun, avec politiques d'accès et ownership explicites.
- Composants visuels réutilisables uniquement lorsqu'ils ne couplent pas les interfaces.

### Isolation obligatoire
- Les données restent sous le contrôle du domaine propriétaire.
- Les politiques RLS vérifient l'utilisateur, l'organisation, le domaine et les droits applicables.
- Le partage d'identité ne vaut pas partage de privilèges.
- Les clients ne contiennent pas de secrets serveur.
- Un produit peut compiler, être testé et être livré sans installer les deux autres.

## 4. Plan d'exécution

### Phase A — Architecture de livraison (en cours)
- [x] Décider trois produits autonomes, pas trois onglets.
- [x] Définir le socle commun et les frontières d'isolation.
- [x] Définir les livraisons Android et Web indépendantes.
- [x] Inventorier les frameworks, outils de build, manifests et pipelines déjà présents dans le dépôt : aucun shell Android ou Web CultureOps Next, aucun manifest Gradle/Android, aucun `package.json`/Vite/Tauri dans `cultureops-next/`; le workspace ne contient que des crates Rust. Le client historique `batch-tracker/` a trois pages Web mais partage son runtime JavaScript et n'est pas une cible Next indépendante. La CI actuelle valide le Rust et les parcours historiques, sans construire de client Next.
- [ ] Définir les identifiants Android définitifs et les domaines/URLs Web.
- [x] Ajouter les contrats de configuration et de capacités par produit (`cultureops-product-config`) : identités Android distinctes, chemins Web distincts et capacités métier strictement séparées ; authentification, stockage hors ligne et synchronisation partagés.

Les identifiants `com.balabs.cultureops.*` et chemins `/mycology/`, `/laboratory/`, `/greentech/` sont des valeurs initiales de développement. Leur disponibilité et les noms de domaine définitifs devront être confirmés avant publication.

### Phase B — Cibles applicatives minimales
- [x] Créer trois premiers points d'entrée Web autonomes (`apps/web/mycology`, `apps/web/laboratory`, `apps/web/greentech`), chacun avec son titre, son identité de domaine, son icône et son parcours d'accueil spécialisé.
- [x] Mutualiser uniquement la fondation visuelle Web, avec une signature chromatique distincte par produit et sans dépendance à un framework tiers.
- [x] Ajouter un contrôle automatisé des trois identités Web dans la CI.
- [x] Choisir une base Android native Gradle/Kotlin (AGP 8.7.3, Kotlin 2.0.21, JDK 17, Gradle 8.9) sans framework UI tiers ; le Web commence par des shells HTML/CSS statiques.
- [x] Créer trois modules Android installables séparément, partageant uniquement `:shared-shell`.
- [x] Attribuer à chaque module son application ID, son label, son activité de lancement et son icône vectorielle.
- [x] Ajouter un contrôle automatisé des identités Android et un build Gradle des trois APK debug dans la CI (validation en cours).
- [x] Ajouter un garde-fou de capacités côté runtime Rust et des tests de refus inter-domaines.
- [ ] Ajouter des cibles de publication indépendantes et des tests de non-dépendance entre les produits.
- [x] Définir un premier contrat ABI C stable (`cultureops-product-bridge`) : codes produit versionnés, profil JSON canonique, liste des capacités et fonction de libération mémoire.
- [x] Ajouter le wrapper Kotlin partagé, l'export JNI Rust et le chargement de `libcultureops_product_bridge.so` dans les trois shells.
- [x] Exposer le contrôle d'accès aux capacités depuis Rust via ABI C et JNI ; les codes inconnus sont refusés et les tests couvrent les autorisations partagées et les refus inter-domaines.
- [x] Ajouter le script de cross-compilation Android arm64-v8a et l'étape CI de packaging de la bibliothèque JNI (validation CI en cours).
- [ ] Étendre le pont aux opérations métier, à l'authentification et au stockage SQLite.

### Phase C — Runtimes et persistance
- [ ] Raccorder les trois clients au runtime Rust commun via des frontières explicites.
- [ ] Finaliser les adaptateurs SQLite Android et IndexedDB Web.
- [ ] Garantir les opérations métier hors ligne et la reprise de synchronisation.
- [ ] Tester la compatibilité des contrats entre versions clientes.

### Phase D — Backend commun, sécurité isolée
- [ ] Finaliser l'authentification et les sessions partagées.
- [ ] Définir l'ownership des tables, buckets et fonctions par domaine.
- [ ] Valider les politiques RLS par produit et par organisation.
- [ ] Tester les refus d'accès croisés entre domaines et organisations.
- [ ] Connecter les trois produits au même projet Supabase sans couplage des interfaces.

### Phase E — Interfaces métier et publication
- [ ] Construire l'interface Mycology.
- [ ] Construire l'interface Laboratory.
- [ ] Construire l'interface GreenTech.
- [ ] Tester chaque parcours métier séparément sur Android et Web.
- [ ] Préparer trois fiches de distribution et trois pipelines de release.

### Contrôle des capacités côté runtime Rust

Le crate `cultureops-product-runtime` fournit une politique immuable par application :
- toutes les applications peuvent demander les capacités partagées (authentification, stockage hors ligne, synchronisation) ;
- Mycology ne peut demander que sa capacité métier ;
- Laboratory ne peut demander que sa capacité métier ;
- GreenTech ne peut demander que sa capacité métier ;
- une demande hors périmètre renvoie une erreur typée `ProductAccessError`, sans ouvrir automatiquement l'accès à un autre domaine.

Cette politique est dérivée de `cultureops-product-config`, la source canonique des identités/capacités. Les tests Rust couvrent l'accès partagé, les refus inter-domaines et l'identité de l'application. Le pont JNI expose maintenant le profil canonique à chaque Activity Android ; le shell vérifie que le nom retourné correspond à son identité et affiche l'état de connexion du moteur Rust. Le pont expose désormais la consultation du profil et la vérification des droits de capacité ; il n'expose toujours aucune opération métier ni adaptateur de persistance.

## 5. Ordre de priorité

1. Terminer l'inventaire technique et fixer les contrats de livraison. **Inventaire terminé : aucun framework client Next préexistant à réutiliser.**
2. Les trois shells Web et les trois modules Android sont présents ; le contrôle CI inclut maintenant le build des trois APK debug. Le raccordement au runtime Rust et les interfaces métier restent à construire.
3. Terminer les runtimes Android/Web, stockage local et synchronisation.
4. Sécuriser et connecter Supabase.
5. Développer les interfaces spécialisées, en commençant par un shell réellement installable plutôt qu'une maquette isolée.
6. Valider chaque produit de bout en bout avant sa publication.

Le travail métier déjà réalisé dans les crates Mycology, Laboratory et GreenTech est conservé. La progression des domaines ne doit pas être artificiellement diminuée ou augmentée par la création des cibles de livraison : le référentiel de progression sera complété avec des jalons dédiés aux trois produits après l'inventaire et la définition des critères d'acceptation.

## 6. Conditions de sortie

La phase d'architecture n'est terminée que lorsque :
- les trois applications ont des identifiants et configurations distincts ;
- chaque client dispose d'une cible de build isolée ;
- les dépendances partagées sont explicites ;
- les tests démontrent qu'aucune application n'exige les deux autres ;
- les frontières de données et de permissions sont documentées ;
- la CI exécute les contrôles pertinents pour chaque cible.

Une décision d'architecture ou un document seul ne vaut pas une application terminée. Les jalons de livraison seront cochés uniquement après preuve de build, tests et vérification des parcours concernés.

### Contrat ABI natif — première tranche

Le crate `cultureops-product-bridge` produit une bibliothèque Rust `cdylib` et expose un header C dans `crates/cultureops-product-bridge/include/cultureops_product_bridge.h`.

- Codes ABI stables : `1 = Mycology`, `2 = Laboratory`, `3 = GreenTech`.
- `cultureops_product_profile_json(code)` renvoie l'identité et les capacités du produit en JSON UTF-8 ; un code inconnu renvoie `NULL`.
- `cultureops_string_free(pointer)` libère la chaîne allouée par Rust.
- Les tests vérifient que les trois profils n'exposent pas les capacités des autres domaines.

Le wrapper Kotlin `NativeProductBridge` charge cette bibliothèque et appelle les exports JNI `nativeProfileJson` et `nativeCanAccess`. Le second délègue à `cultureops_product_can_access` : il retourne 1 uniquement si la politique Rust du produit autorise la capacité demandée ; tout code produit/capacité inconnu est refusé. Les codes de capacité sont stables : `1 = Authentication`, `2 = OfflineStorage`, `3 = Synchronization`, `4 = Mycology`, `5 = Laboratory`, `6 = GreenTech`. Les tests du pont couvrent les trois domaines, les capacités partagées et les codes invalides. Chaque Activity transmet son code produit stable (Mycology 1, Laboratory 2, GreenTech 3) et compare le profil retourné à son identité attendue. Le script `scripts/build-android-rust.sh` compile actuellement la cible Android `aarch64-linux-android` et place la bibliothèque dans `shared-shell/src/main/jniLibs/arm64-v8a`. Le workflow CI installe l'NDK, cross-compile le crate et construit les trois APK. Les autres ABI Android, les opérations métier, l'authentification et le stockage ne sont pas encore raccordés.
