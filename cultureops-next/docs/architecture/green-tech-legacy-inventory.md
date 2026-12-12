# Green Tech — inventaire des fonctionnalités historiques

**Statut :** audit de code en lecture seule, branche publique `main` observée pendant la migration.  
**Propriétaire cible :** `cultureops-green-tech`.  
**Règle :** réutiliser les fonctions historiques ; ne pas réécrire les intégrations fournisseurs dans le noyau Rust.

## 1. Fonctionnalités observées dans l'ancienne interface

Source principale : `batch-tracker/environmental-data.js` (interface Green Tech historique).

Le module :
- vérifie l'authentification Supabase avant d'ouvrir l'espace ;
- lit les sites depuis la table `locations` ;
- lit les observations historiques depuis `environmental_observations` ;
- lance l'import ou l'actualisation NASA POWER par `nasa-power-agroclimate` ;
- affiche les variables météo/agroclimatiques, leur couverture temporelle et leur état de cache ;
- distingue explicitement les estimations griddées NASA POWER des mesures locales ;
- affiche une carte Leaflet, un marqueur de site et un cercle indicatif de maille ;
- affiche un contexte régional MODIS NDVI 16 jours et une couche de réflectance visible NASA GIBS ;
- recherche des scènes Sentinel-2, trie les résultats selon la couverture nuageuse et la date ;
- demande un aperçu NDVI pour une scène, puis compare les statistiques de deux dates ;
- conserve une date de scène distincte de la période météo ;
- invalide les requêtes obsolètes lorsque le site ou la session change.

Ce n'est donc pas seulement un écran météo : il y a un espace de sites, des observations, des séries climatiques, une carte, des couches satellitaires, un catalogue de scènes et une comparaison NDVI.

## 2. Services et fonctions Edge identifiés

| Capacité | Fonction | Rôle observé |
|---|---|---|
| NASA POWER | `nasa-power-agroclimate` | Collecte historique à la demande et persistance d'observations agroclimatiques |
| NASA POWER | `nasa-power-scheduled-import` | Import planifié ; conserver son exécution et son contrôle d'accès |
| Sentinel-2 | `copernicus-sentinel-catalogue` | Recherche en lecture seule de métadonnées de scènes L2A |
| Sentinel-2 | `earth-search-sentinel2-ndvi-preview` | Génération d'un aperçu raster et statistiques NDVI depuis les COG publics Earth Search |
| MODIS / NASA GIBS | Tuiles WMTS publiques | Contexte régional true-colour et NDVI composite 16 jours, sans les confondre avec le NDVI Sentinel-2 parcellaire |

Le code historique référence aussi la fonction `earth-search-sentinel2-catalogue` dans `searchSatellite()`. **Aucune fonction Edge portant ce nom n'a été trouvée dans l'arborescence `supabase/functions` de la branche `main` auditée.** L'interface prévoit alors un secours Copernicus. Le nouveau client ne doit pas dépendre de cet endpoint absent : utiliser le catalogue Copernicus existant pour les scènes, puis Earth Search NDVI preview pour le rendu, jusqu'à ce qu'un endpoint catalogue Earth Search soit réellement livré et testé.

## 3. Données et contrats existants

Tables utilisées par le module historique :
- `locations` : registre de sites et coordonnées ;
- `environmental_observations` : observations environnementales importées.

Le modèle Rust Green Tech doit préserver au minimum :
- l'identifiant du site et sa provenance ;
- le fournisseur et le jeu de données ;
- le code de variable, la valeur et l'unité ;
- la période observée et la date de collecte ;
- la résolution spatiale lorsqu'elle est connue ;
- le type d'observation (estimation griddée, observation dérivée satellite, mesure capteur, saisie manuelle) ;
- le statut qualité et les limites d'interprétation.

Aucune migration de ces tables n'est incluse dans cette étape. Les fonctions et politiques existantes restent la source opérationnelle jusqu'à une migration explicitement approuvée.

## 4. Audit OSINT : résultat limité, pas de conclusion hâtive

Les recherches textuelles dans le dépôt sur les termes `OSINT`, `veille`, `intelligence` et les termes voisins n'ont pas révélé de module dédié clairement nommé OSINT. Le dépôt contient en revanche des capacités de données publiques environnementales et Earth Observation, notamment la stratégie Dunia / EO Africa.

Cela ne suffit pas à conclure que l'ancienne application ne possède aucune fonctionnalité OSINT : elle peut être implémentée sous un autre vocabulaire ou dans un service externe. Avant de déclarer cette partie migrée, il faut continuer l'inventaire des écrans, appels réseau, fonctions Edge, tâches planifiées et sources externes de l'ancienne application. Ne pas remplacer cet audit par une liste théorique de fournisseurs.

### Vérifications complémentaires réalisées

Les modules `batch-tracker/environmental-data.js`, `batch-tracker/tracker.js`, `batch-tracker/workspace-interactions.js` et `batch-tracker/workspace.html` ont été inspectés pour leurs appels réseau et leurs intégrations. Dans les modules inspectés, les appels identifiés concernent NASA POWER, Copernicus Sentinel-2, Earth Search NDVI preview, NASA GIBS/MODIS, les données du workspace et la synchronisation Notion ; aucun flux RSS, collecteur web, moteur de veille scientifique ou connecteur OSINT autonome n'y a été identifié.

Les occurrences de « alert » dans les migrations récentes consultées concernent l'approbation et la publication d'alertes du passeport produit (workflow qualité/traçabilité), pas un flux de veille environnementale ou OSINT. Cette distinction évite de réutiliser par erreur une fonction d'alerte métier comme moteur de veille.

**Portée de cette vérification :** elle couvre les fichiers listés et les fonctions Edge repérées dans leurs appels ; elle ne prouve pas l'absence d'un service externe, d'une intégration non référencée ou d'un module dont le vocabulaire est différent. L'audit reste ouvert jusqu'à recoupement avec les écrans restants, les tâches planifiées et les services réellement utilisés dans l'ancienne application.

## 5. Plan d'intégration dans Green Tech

1. Extraire les modèles et contrats Green Tech dans un crate autonome, sans dépendance vers Mycologie ou Laboratoire.
2. Créer un adaptateur Supabase client qui appelle les fonctions Edge existantes avec la session vérifiée ; aucun secret fournisseur dans Rust ou le client.
3. Valider chaque réponse externe : schéma, site, période, unité, source, résolution, qualité et limites.
4. Séparer la lecture historique, la collecte à la demande et l'import planifié ; ne pas déclencher de collecte à chaque lecture.
5. Définir un cache local Green Tech avec provenance et date de fraîcheur, distinct des mesures de laboratoire.
6. Tester les erreurs réseau, les réponses partielles, les doublons, les périodes sans données, les changements de site/session et les réponses obsolètes.
7. Conserver les autorisations et RLS actuelles ; aucun changement de schéma ou d'écriture partagée sans validation dédiée.

## 6. Interdictions de mélange

- Une donnée NASA POWER n'est pas un relevé de capteur local.
- Une couche MODIS kilométrique n'est pas une analyse de parcelle.
- Le catalogue Sentinel-2 ne télécharge pas automatiquement une scène.
- Un aperçu NDVI n'est pas une mesure de rendement ni un diagnostic biologique.
- Les sites et observations Green Tech ne deviennent pas des entités Mycologie ou Laboratoire.
- Les écrans multi-domaines peuvent afficher ces informations ensemble, mais les contrats, autorisations et propriétaires restent séparés.
