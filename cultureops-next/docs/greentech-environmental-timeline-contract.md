# GreenTech — contrat de chronologie environnementale

## Objectif

Fournir une lecture chronologique commune des informations disponibles pour un site sans fusionner les données, leurs méthodes de production ou leur niveau de preuve.

La première tranche Web combine deux familles déjà persistées :
- déclarations du journal de terrain (\`greentech_field_notes\`) ;
- estimations météorologiques quotidiennes importées (\`environmental_observations\`, famille `weather\`).

La chronologie est une projection de lecture. Elle ne crée pas une nouvelle table, ne copie aucune donnée et ne modifie pas les sources.

## Identité et provenance des entrées

| Type d'entrée | Source | Sens de la date | Provenance affichée |
|---|---|---|---|
| `field_note\` | `greentech_field_notes\` | `observed_at\`, sinon `created_at\` explicitement signalé comme date d'enregistrement | Déclaration humaine ; saisie directe ou assistant externe confirmé |
| `weather\` | `environmental_observations\` avec `data_family='weather'\` | `observed_at\` uniquement | Estimation externe sur grille ; fournisseur et jeu de données conservés |

Règles :
- Une note sans date d'observation peut apparaître à sa date d'enregistrement, mais l'interface indique explicitement ce repli. Elle n'est jamais antidatée.
- Une observation fournisseur sans `observed_at\` valide est exclue de la chronologie ; aucune date n'est inventée.
- Une note de catégorie `weather\` reste une déclaration humaine. Sa catégorie ne la transforme jamais en mesure météo.
- Une valeur NASA POWER reste une estimation sur grille, jamais une mesure de station ou de capteur.
- L'ordre est chronologique décroissant. Les égalités sont départagées de manière déterministe par type puis identifiant.
- Les champs d'origine restent disponibles dans chaque entrée normalisée ; les valeurs sources ne sont pas réécrites.

## Périmètre et limites de la première tranche

- L'interface Web GreenTech propose un sélecteur de site et assemble les notes avec les observations NASA POWER de la période météo sélectionnée.
- Les deux sources sont chargées indépendamment : une indisponibilité partielle n'efface pas les entrées de la source disponible.
- Les notes sans coordonnées restent consultables dans la chronologie ; les observations météo ne sont chargées que pour un site géoréférencé.
- La chronologie n'inclut pas encore les scènes Sentinel-2 ni les aperçus NDVI : le catalogue renvoie actuellement des résultats temporaires à la recherche et aucune persistance satellite dans `environmental_observations\` n'est établie sur cette branche.
- L'application Android native dispose maintenant d'une vue agrégée dans l'espace Environnement. Elle charge les notes et les estimations météo indépendamment, conserve les éléments disponibles en cas d'échec partiel et signale la date d'enregistrement lorsqu'elle remplace une date d'observation absente.
- Aucun capteur IoT n'est injecté dans cette vue. Les futures mesures instrumentales devront conserver l'identité de l'appareil, la méthode, l'unité et l'horodatage, et être ajoutées comme une famille distincte — jamais requalifiées en estimations.

## Vérification

Le script `cultureops-next/scripts/check-greentech-timeline.mjs\` couvre le tri, la date d'enregistrement de repli, la distinction entre déclaration humaine et estimation sur grille, la provenance NASA POWER, la résolution spatiale et l'exclusion des entrées sans date exploitable.

La CI GreenTech Web vérifie la syntaxe du module, le contrat pur et les garde-fous structurels. Le workflow CI du dépôt exécute également les tests unitaires Gradle de l'application Android GreenTech. Un test navigateur réel, une vérification d'accessibilité et une validation sur appareil Android restent nécessaires avant de déclarer la vue prête à déployer.
