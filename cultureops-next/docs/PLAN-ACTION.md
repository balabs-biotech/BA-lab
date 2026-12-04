# CultureOps Next — plan d'action et avancement

Dernière mise à jour : 2 décembre 2026  
Branche de travail : `feat/cultureops-next-foundation`  
Base : `main` — commit `27e697f6a5c15683ebce6b93e906403ac78455d8`

## Règles de pilotage

- Chaque passe se termine par un commit identifiable, des tests exécutés et un relevé d'avancement.
- Le pourcentage global est calculé avec les pondérations ci-dessous ; il ne représente pas le nombre de fichiers créés.
- Une fonctionnalité n'est comptée comme terminée que si son comportement est testé et son raccordement vérifié.
- L'ancien `batch-tracker/` et le backend Supabase restent intacts jusqu'à la bascule formelle.
- Les écritures de test utilisent une organisation/données de test, jamais les données de production.
- Les changements de schéma Supabase sont exclus de ce chantier frontend sauf nécessité prouvée et revue séparément.

## Pondération globale

| Phase | Poids | Livrable de sortie |
|---|---:|---|
| 1. Sécurisation et inventaire | 8 % | Baseline, cartographie des fonctions et registre des dépendances |
| 2. Architecture et contrats | 12 % | Architecture approuvée, modèles et ports testables |
| 3. Socle technique | 12 % | Application installable, typée, testée et compilée en CI |
| 4. Expérience et design system | 16 % | Trois directions comparées, système validé et responsive |
| 5. Connexion Supabase | 18 % | Authentification, contexte organisationnel et lectures sécurisées |
| 6. Reprise fonctionnelle | 22 % | Cas d'usage et parcours métier validés par module |
| 7. Durcissement et bascule | 12 % | QA complète, observabilité, documentation et déploiement réversible |
| **Total** | **100 %** | |

## Phase 1 — Sécurisation et inventaire (8 %)

- [x] Créer une branche isolée basée sur le commit courant de `main`.
- [x] Relever le commit de référence et les permissions de dépôt.
- [x] Identifier les PR ouvertes touchant CultureOps, BAL-JSON et les migrations.
- [x] Recenser les principaux fichiers et leur taille.
- [x] Cartographier les fonctions métier principales, leurs dépendances DOM et les surfaces globales.
- [x] Relever les tables, RPC et Edge Functions principales ; corréler les schémas BAL-JSON et migrations sensibles.
- [x] Classer les éléments à reprendre, extraire, adapter ou abandonner dans le registre de réutilisation.
- [ ] Associer à chaque fonction reprise un test de caractérisation et une preuve de parité (inventaire effectué ; couverture historique à construire module par module).

## Phase 2 — Architecture et contrats (12 %)

- [x] Définir la séparation interface / application / domaine / infrastructure.
- [x] Définir la règle de source de vérité Supabase unique.
- [x] Définir le principe de modularité par secteur et par capacité.
- [~] Définir les modèles de domaine canoniques à partir du schéma réel (premiers modèles Auth/organisation et Culture ; reste du domaine à couvrir).
- [~] Définir les contrats des ports et dépôts (ports Auth et catalogue Culture ; autres dépôts à formaliser).
- [~] Définir les enveloppes de résultat, erreurs et pagination (contrat du catalogue Culture posé ; filtres et transactions à spécifier).
- [x] Définir le contexte authentifié et l'isolation organisationnelle (contrats Auth/organisation, invalidation des opérations obsolètes, contrôles de changement d'organisation et vérification des politiques RLS).
- [ ] Définir le contrat d'import BAL-JSON et ses états d'incertitude.
- [ ] Documenter les décisions techniques (ADR) et les dépendances autorisées.

## Phase 3 — Socle technique (12 %)

- [x] Créer l'application React + TypeScript + Vite dans un répertoire distinct.
- [x] Définir le chemin de build GitHub Pages sans modifier le site actuel.
- [x] Ajouter un contrat de configuration Supabase côté navigateur.
- [x] Ajouter les tests de sécurité de ce contrat (9 cas, dont clés secrètes et formats publics).
- [x] Générer et versionner le lockfile npm (`cultureops-next/package-lock.json`, lockfile v3, 80 paquets ; CI utilise `npm ci`).
- [x] Vérifier install, tests, typecheck et build en GitHub Actions sur le commit `11223cfb` (61/61 tests, prototype, architecture, TypeScript, Vite et `dist/index.html` réussis).
- [x] Faire passer les contrôles GitHub Actions dédiés à CultureOps Next.
- [ ] Ajouter les règles de lint/format et la politique de mise à jour des dépendances.
- [ ] Ajouter le socle d'erreurs, logs et états de chargement sans connecter encore les données.

## Phase 4 — Expérience et design system (16 %)

- [ ] Clarifier les parcours principaux avec des scénarios concrets de myciculteur, technicien et utilisateur laboratoire.
- [ ] Étudier 5 à 10 références pertinentes et extraire leurs principes utiles.
- [x] Construire trois directions réellement différentes (Workbench, Carnet, Atlas) dans un prototype autonome.
- [ ] Tester les interactions et comparer les trois directions dans un navigateur desktop/mobile avant sélection.
- [ ] Faire choisir une direction avant intégration dans les modules de production.
- [ ] Définir tokens, typographie, espacements, couleurs, iconographie, densité et responsive.
- [ ] Définir une navigation principale stable et explicite.
- [ ] Définir fiche, historique et réseau biologique comme vues complémentaires.
- [ ] Couvrir états vide, chargement, erreur, succès, désactivé, données longues et traduction.
- [ ] Vérifier clavier, lecteur d'écran, tactile, zoom 200 %, RTL et mouvement réduit.

## Phase 5 — Connexion Supabase (18 %)

- [x] Valider le projet Supabase cible depuis la configuration autorisée, sans inscrire d'identifiant secret dans le code (BALabs actif/sain, schéma public inspecté en lecture seule).
- [x] Créer le client Supabase unique et testable, lié aux types générés depuis le schéma public (typecheck et build CI réussis).
- [x] Implémenter le cycle de session et les changements d'état d'authentification (contrôleur à révisions ; tests exécutés en CI).
- [x] Charger le contexte utilisateur et l'organisation active (adaptateur `getUser` + `claim-ba-labs` ; tests unitaires et CI réussis, sans création de données métier).
- [x] Empêcher l'affichage de données obsolètes entre organisations (révision de requête, `clear()` à la déconnexion et garde UI sur l'identifiant d'organisation ; tests de course).
- [x] Récupérer les cultures en lecture seule (use case paginé, dépôt Supabase, contrôleur et écran raccordés ; test réel avec compte authentifié encore à effectuer).
- [~] Définir les politiques de rafraîchissement et d'invalidation (révision de requête et invalidation à la déconnexion ; cache persistant non prévu à ce stade).
- [ ] Tester les profils autorisés, refusés, session expirée et accès multi-organisation.
- [~] Vérifier les politiques RLS en lecture seule : `cultures_select` est limitée à `authenticated` et `private.is_org_member(organization_id)` ; test d'accès avec une vraie session dédiée encore requis.

## Phase 6 — Reprise fonctionnelle (22 %)

Ordre initial proposé, à confirmer par l'inventaire du moteur :

1. Référentiels et sélecteurs de contexte.
2. Cultures : catalogue, fiche et filiation.
3. Journal : observations, mesures et historique.
4. Production : lots, étapes, lieux, environnements et contrôles qualité.
5. Protocoles, expériences et unités expérimentales.
6. Import BAL-JSON : prévisualisation, validation, confirmation, reprise sûre après résultat incertain.
7. Analyses, visualisations et exports.
8. Modules spécifiques Mycology, GreenTech et Laboratory.

Chaque capacité suit le même cycle : contrat → test unitaire → adaptateur Supabase → test d'intégration → composant UI → scénario navigateur → comparaison avec le comportement historique.

## Phase 7 — Durcissement et bascule (12 %)

- [ ] Exécuter les tests unitaires, intégration et scénarios navigateur.
- [ ] Vérifier les droits RLS et les frontières entre organisations.
- [ ] Tester les scénarios de panne réseau, session expirée et réponse serveur partielle.
- [ ] Vérifier performance, mémoire, taille des bundles et chargements différés.
- [ ] Vérifier desktop, tablette, mobile, RTL, clavier et zoom.
- [ ] Mettre en place observabilité sans données personnelles excessives.
- [ ] Documenter procédures d'exploitation, diagnostic et retour arrière.
- [ ] Déployer à une URL de prévisualisation distincte.
- [ ] Comparer les workflows critiques avec l'ancienne interface.
- [ ] Basculer seulement après validation ; maintenir l'ancienne interface en secours pendant la période de stabilisation.

## Suivi de la première passe

| Élément | État | Preuve |
|---|---|---|
| Branche dédiée | Terminé | `feat/cultureops-next-foundation` |
| Baseline | Terminé | Commit de base noté ci-dessus |
| PR concurrentes identifiées | Terminé | PR #404, #410, #411, #413 et travaux BAL-JSON #405–#407 |
| Inventaire structurel | Terminé pour la première cartographie | Listing de `batch-tracker/`, workflow et fichiers principaux |
| Architecture initiale | Terminé | `ARCHITECTURE.md` |
| Registre de réutilisation initial | Terminé | `REUSE-REGISTER.md` et `FUNCTION-INVENTORY.md` |
| Exploration visuelle initiale | Prototype créé | `prototypes/record-directions.html` et `DESIGN-EXPLORATION.md` ; navigateur non encore vérifié |
| Décision Rust | Terminé | `RUST-DECISION.md` |
| Socle applicatif initial | Validé | 61/61 tests, prototype, frontières d'architecture, typecheck, build Vite et entrée statique validés en CI ; lockfile v3 versionné |

**Avancement global au 2 décembre 2026 : 39 %.**

Calcul transparent par jalons pondérés : phase 1 = 7/8 (7,0 points sur 8) ; phase 2 = 4/9 (5,33 points sur 12 : architecture, source de vérité, modularité, premiers ports et contrats ; BAL-JSON et couverture canonique complète restent à faire) ; phase 3 = 7/9 (9,33 points sur 12 : application, configuration, tests de sécurité, lockfile, CI, typecheck et build validés ; lint/format et observabilité applicative restent à faire) ; phase 4 = 1/10 (1,6 point sur 16 : trois directions prototypées, sans comparaison navigateur ni choix final) ; phase 5 = 7/9 (14 points sur 18 : Auth, contexte organisationnel, invalidation anti-fuite, catalogue Culture en lecture seule, tests et vérification statique RLS ; test de session réelle, profils et accès multi-organisation restent à faire) ; phase 6 = 0,5/8 (1,375 point sur 22 : premier module Culture raccordé en lecture seule, sans validation navigateur et métier complète) ; phase 7 = 0/10 (0 point). Total non arrondi : 38,64 %, affiché à 39 %.

**Ce que 39 % signifie :** le nouveau socle est compilable et testé ; l'authentification et le premier parcours de lecture Culture sont branchés dans la nouvelle interface. Cela ne signifie ni que l'interface est terminée, ni que toutes les données métier ont été reprises, ni que la bascule est prête. L'ancienne application reste intacte.


## Résultat technique de la passe suivante

- [x] Ajout d'un inventaire précis des 18 tables, 11 RPC, 6 hooks globaux et du flux BAL-JSON : `FUNCTION-INVENTORY.md`.
- [x] Tests de caractérisation du contrat de configuration Supabase, avec un premier test rouge démontrant l'acceptation d'une clé inconnue.
- [x] Correction : seuls les formats browser-safe attendus (`sb_publishable_*` ou JWT de rôle `anon`) sont acceptés ; les clés `sb_secret_*`, `service_role`, JWT privilégiés ou non reconnus sont rejetés.
- [x] Tests ciblés : 9 réussites sur Node 22.16 ; vérification TypeScript isolée avec le compilateur local disponible.
- [x] Ajout du contrôle de CultureOps Next au workflow CI existant, pour ne pas compter sur un workflow nouvellement ajouté qui ne serait pas encore actif dans la branche par défaut.
- [ ] Le build Vite complet, l'installation réelle des dépendances et le résultat GitHub Actions restent à confirmer ; l'environnement local ne résout pas le registre npm ni GitHub.


## Résultat de l'exploration UI

- [x] Trois directions construites avec la même fiche de culture et les mêmes données fictives : Instrumental Workbench, Field Notebook, Biological Atlas.
- [x] Navigation du prototype entre Fiche / Journal / Réseau.
- [x] Recherche locale des cultures et sélection d'un dossier de démonstration.
- [x] Ajout d'observation local, sans appel API ni écriture serveur.
- [x] Contrôle syntaxique du script inline et vérification structurelle du prototype.
- [x] Test automatisé ajouté au CI pour valider les trois modèles, les commandes et l'absence d'accès backend.
- [ ] Vérification réelle du rendu navigateur et capture desktop/mobile.
- [ ] Retour utilisateur et choix de la direction ; aucune variante n'est promue au frontend de l'application avant cela.

## Vérifications réellement exécutées dans cette passe

| Contrôle | Résultat |
|---|---|
| Configuration Supabase : tests Node 22.16 | 9 réussites / 9 |
| TypeScript du module de configuration avec tsc local 5.8.3 | Réussi |
| Syntaxe du JavaScript inline du prototype | Réussie |
| Structure du prototype | 3 templates identifiés, vues et formulaire local présents |
| Appels Supabase / réseau dans le prototype | Aucun détecté |
| Installation npm et lockfile | Non exécutés : accès au registre npm indisponible dans l'environnement local |
| Build complet Vite + React | Non confirmé |
| GitHub Actions | Aucun check-run / workflow-run retourné pour la tête de PR ; statut CI non vérifié |

Le pourcentage reflète les jalons pondérés accomplis, pas le volume de fichiers écrits. La validation visuelle navigateur n'est pas comptabilisée.


## Passe Auth / runtime — dépôt du 2 décembre 2026

- [x] Inspection en lecture seule du projet Supabase BALabs : projet actif/sain, PostgreSQL 17.6, schéma public et fonction Edge `claim-ba-labs` active version 10.
- [x] Génération des types TypeScript depuis le schéma public Supabase réel.
- [x] Contrat des rôles `owner/admin/member/viewer`, organisation `BA-LABS` et validation stricte du retour Edge.
- [x] Adaptateur unique pour session, identité vérifiée (`auth.getUser()`), connexion, création de compte, déconnexion et événements d'authentification.
- [x] Contrôleur de session sans React/DOM, avec révision d'opération pour invalider les réponses obsolètes.
- [x] Le listener Supabase reste synchrone ; les appels Auth/Edge sont différés hors du callback.
- [x] Les événements `SIGNED_IN` identiques pour le même utilisateur sont dédupliqués ; un changement d'utilisateur déclenche une nouvelle vérification.
- [x] Une déconnexion pendant la vérification réseau empêche le lancement ultérieur du claim organisationnel.
- [x] Runtime unique et écran de connexion/déconnexion connectés aux ports.
- [x] Sortie explicite disponible même lorsqu'un accès organisationnel est refusé.
- [x] Test d'architecture ajouté au CI pour interdire les appels Supabase directs dans React et les dépendances DOM/Supabase dans les couches application/domaine.
- [x] Exécuter les 49 tests du nouveau socle : 49 réussites / 0 échec.
- [x] Exécuter le typecheck et le build complets en CI : succès.
- [~] Générer et versionner `package-lock.json` : généré en CI, artefact validé ; commit automatique de bootstrap en attente.
- [ ] Vérifier le parcours login/logout sur un environnement de test Supabase distinct ou des comptes dédiés, sans créer de donnée sur le projet de production.

### Contrainte serveur découverte

La fonction de production `claim-ba-labs` ne fournit pas de workflow d'invitation général : son bootstrap est réservé à un compte administrateur explicitement autorisé dans son code. Le nouveau frontend respecte ce refus et n'écrit jamais directement dans `organization_members`. L'ouverture multi-utilisateur nécessitera un chantier serveur séparé, audité et testé.

### État des contrôles

| Vérification | État |
|---|---|
| Tests ciblés du contrat public initial | Exécutés précédemment, succès |
| 61 tests du domaine/Auth/runtime/catalogue Culture | 61 réussites / 0 échec en CI |
| Typecheck complet | Réussi en CI sur le commit `6e957286` |
| Build Vite | Réussi en CI ; `dist/index.html` présent |
| GitHub Actions pour la tête de PR | Réussi sur le commit `6e957286`; nouvelle exécution de bootstrap du lockfile en cours |
| Lockfile npm | Généré et artefact CI vérifié (45 763 octets, lockfileVersion 3, 80 paquets) ; versionnement en cours |


## Validation CI complète — commit 6e957286

Workflow : `CultureOps Next`  
Résultat : succès.

| Étape | Résultat |
|---|---|
| Installation des dépendances exactes | Réussi |
| Tests unitaires et contrats | 49 réussites / 0 échec |
| Prototype des trois directions | Réussi |
| Garde-fous de frontières architecturales | Réussi |
| TypeScript strict | Réussi |
| Build Vite de production | Réussi |
| Présence de `dist/index.html` | Réussi |

Le run a produit un artefact `cultureops-next-package-lock` (lockfile v3, 80 paquets). Le workflow le versionne automatiquement une seule fois ; les exécutions suivantes utiliseront `npm ci`.


## Passe — premier catalogue métier en lecture seule

**Commit de validation :** `11223cfbf0aa27d62bad53e6e5c7f2c7387cd87a`  
**Workflow CI :** succès — 61 tests / 61 réussites, 0 échec ; typecheck strict ; build Vite ; entrée statique vérifiée.  
**Lockfile :** `cultureops-next/package-lock.json`, version 3, 80 paquets ; job de versionnement exécuté.

### Ce qui est maintenant raccordé

- [x] Modèle métier minimal `CultureSummary` et contrat de page paginée.
- [x] Use case `listCultures` : validation UUID organisation, pagination bornée (1–100), lecture limitée et look-ahead pour détecter la page suivante.
- [x] Dépôt Supabase strictement en lecture : sélection des colonnes utiles, filtre `organization_id`, ordre déterministe, validation de la réponse et erreurs stabilisées.
- [x] Contrôleur de catalogue : états idle/loading/ready/error, invalidation des requêtes obsolètes et effacement lors de la déconnexion.
- [x] Interface React raccordée au contrôleur : liste, états vide/chargement/erreur, pagination et relance.
- [x] Protection contre l'affichage transitoire du catalogue d'une organisation précédente lors d'un changement de contexte.
- [x] Tests use case, dépôt et contrôleur inclus dans la suite CI.
- [x] Vérification SQL en lecture seule des politiques Supabase : `cultures` a RLS activé ; la politique SELECT est réservée à `authenticated` et utilise `private.is_org_member(organization_id)`. Cette fonction est `STABLE SECURITY DEFINER` avec `search_path` fixé à `pg_catalog, public`.

### Limites explicites

- [ ] Exécuter le parcours avec un compte de test authentifié et confirmer le retour réel de lignes autorisées.
- [ ] Confirmer le refus d'un compte sans appartenance et l'absence de fuite entre deux organisations avec deux comptes dédiés.
- [ ] Vérifier visuellement desktop/mobile dans un navigateur et comparer le parcours avec l'ancien tracker.
- [ ] Ajouter les fiches Culture, filiation et historique ; seul le catalogue de base est livré.
- [ ] Ajouter les tests navigateur et d'accessibilité.

Aucune donnée métier n'a été écrite dans Supabase pendant cette passe ; aucune migration n'a été exécutée.
