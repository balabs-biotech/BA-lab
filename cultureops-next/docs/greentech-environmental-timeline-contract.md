# GreenTech — contrat de chronologie environnementale

## Objectif

Fournir une lecture chronologique commune des informations disponibles pour un site sans fusionner les données, leurs méthodes de production ou leur niveau de preuve.

La chronologie combine deux sources persistées et les résultats de catalogue satellite actuellement chargés en mémoire :
- déclarations du journal de terrain (`greentech_field_notes`) ;
- estimations météorologiques quotidiennes importées (`environmental_observations`, famille `weather`) ;
- résultats temporaires du catalogue Copernicus Sentinel-2 issus de la dernière recherche de scènes du site sélectionné.

La chronologie est une projection de lecture. Elle ne crée pas de nouvelle table, ne copie aucune donnée et ne modifie pas les sources.

## Identité et provenance des entrées

| Type d'entrée | Source | Sens de la date | Provenance affichée |
|---|---|---|---|
| `field_note` | `greentech_field_notes` | `observed_at`, sinon `created_at` explicitement signalé comme date d'enregistrement | Déclaration humaine ; saisie directe ou assistant externe confirmé |
| `weather` | `environmental_observations` avec `data_family='weather'` | `observed_at` uniquement | Estimation externe sur grille ; fournisseur et jeu de données conservés |
| `satellite_scene` | Résultats en mémoire de la recherche Copernicus | `acquired_at` ; si seule une date est fournie, affichage date seule | Résultat temporaire du catalogue Sentinel-2, explicitement non persisté ; identifiant, plateforme, couverture nuageuse et URL officielle conservés |

Règles :
- Une note sans date d'observation peut apparaître à sa date d'enregistrement, mais l'interface indique explicitement ce repli. Elle n'est jamais antidatée.
- Une observation fournisseur sans `observed_at` valide est exclue de la chronologie ; aucune date n'est inventée.
- Une note de catégorie `weather` reste une déclaration humaine. Sa catégorie ne la transforme jamais en mesure météo.
- Une valeur NASA POWER reste une estimation sur grille, jamais une mesure de station ou de capteur.
- Une scène Sentinel-2 provient d'une recherche de catalogue en mémoire ; elle n'est pas un événement stocké en base. Une date sans heure est affichée comme date seule, sans heure fictive.
- Seul l'hôte HTTPS exact du navigateur Copernicus est exposé comme lien.
- L'ordre est chronologique décroissant. Les égalités sont départagées de manière déterministe par type puis identifiant.
- Les champs d'origine restent disponibles dans chaque entrée normalisée ; les valeurs sources ne sont pas réécrites.

## Contexte de site partagé et requêtes asynchrones

- Dans le Web, les sélecteurs du journal, de la météo, de la chronologie et du catalogue satellite convergent vers le même site actif. Un changement invalide les réponses météo, chronologie, catalogue et NDVI devenues obsolètes, puis efface les résultats temporaires de l'ancien site.
- Le contexte Web est défini par l'identité du site **et** ses coordonnées. Une modification de latitude/longitude sur le même identifiant invalide également les chargements météo et chronologie en cours, efface les résultats météo/satellite/NDVI liés aux anciennes coordonnées et relance la chronologie avec les coordonnées actualisées. Les représentations numériques équivalentes (nombre ou chaîne numérique) ne provoquent pas de réinitialisation inutile.
- Dans Android, les sélecteurs Environnement et Satellite partagent également le même site actif. Le changement de site invalide les requêtes en attente et vide les observations, scènes et aperçus NDVI précédents.
- Les callbacks initiaux des sélecteurs Android ne changent pas silencieusement le site actif lors de l'ouverture d'un écran.
- Les réponses asynchrones ne peuvent mettre à jour l'interface que si leur version de requête correspond encore au contexte actif. Les changements de session invalident aussi les requêtes dépendantes de l'organisation.

## Périmètre et limites de la première tranche

- L'interface Web GreenTech propose un sélecteur de site et assemble les notes, les observations NASA POWER de la période météo sélectionnée et les scènes du dernier résultat de recherche satellite du même site.
- L'application Android native dispose de la même projection dans l'espace Environnement. Elle charge les notes et les estimations météo indépendamment, conserve les éléments disponibles en cas d'échec partiel et peut ajouter les scènes de la dernière recherche satellite du site.
- Les scènes Sentinel-2 restent des résultats temporaires en mémoire ; les aperçus NDVI restent dans leur espace satellite et ne sont pas convertis en séries persistées.
- Les notes sans coordonnées restent consultables dans la chronologie ; les observations météo ne sont chargées que pour un site géoréférencé.
- Aucun capteur IoT n'est injecté dans cette vue. Les futures mesures instrumentales devront conserver l'identité de l'appareil, la méthode, l'unité et l'horodatage, et être ajoutées comme une famille distincte — jamais requalifiées en estimations.

## Vérification

Les tests de projection couvrent le tri, la date d'enregistrement de repli, la distinction entre déclaration humaine et estimation sur grille, les métadonnées de catalogue Sentinel-2, les dates d'acquisition sans heure, la validation de l'hôte Copernicus et l'exclusion des dates invalides.

La CI GreenTech Web vérifie la syntaxe du module, le contrat pur et les garde-fous structurels. Un workflow dédié exécute les tests unitaires Gradle de l'application Android GreenTech. Un test navigateur réel, une vérification d'accessibilité et une validation sur appareil Android restent nécessaires avant de déclarer la vue prête à déployer.
