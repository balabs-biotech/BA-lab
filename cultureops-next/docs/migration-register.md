# Registre de récupération et de migration

Ce registre distingue les fonctionnalités confirmées dans l'application actuelle des éléments qui restent à examiner. Une fonctionnalité n'est déclarée récupérée qu'après localisation du code, compréhension de ses dépendances, contrat explicite et test de parité.

| Domaine | Existant identifié | Action dans Next | État |
|---|---|---|---|
| Authentification / organisation | `getSession`, `claimBALabs`, `onAuthStateChange` dans `batch-tracker/tracker.js` | Gateway isolé, session, claim via Edge Function existante | Gateway implémenté ; parité et parcours navigateur à valider |
| Cultures | Table `cultures`, logique de création/lecture dans `tracker.js` | Catalogue Mycology en lecture seule | Contrat vérifié ; catalogue et fiche détaillée en lecture seule ; filiation et journal scientifique raccordés ; validation CI et navigateur en attente |
| Matériaux | Table `materials` et règles d'accès RLS | Jointure de lecture du matériel lié au catalogue cultures | Lecture liée intégrée au catalogue ; autres usages à extraire |
| Lots / étapes | Tables `batches`, `batch_stages`, contrôles QC | Cas d'utilisation et historique d'étapes testés | À extraire |
| Expériences | Tables `experiments`, `experimental_units` | Modèles et relations à cartographier | À examiner |
| Observations / mesures | Tables `events`, `measurements`, `variables`, `units` | Validation pure puis persistance via adaptateur | À extraire |
| Protocoles | Tables `protocols`, `protocol_versions` | Versionnement et exécution à documenter | À examiner |
| Environnements | Tables `environments`, `locations` et données associées | Historique environnemental et séries temporelles | À examiner |
| Lignées biologiques | `mycology-lineage-visuals.js`, données issues du DOM | Transformer en visualisation data-driven | À refactoriser |
| Chronologie | `mycology-activity-timeline.js` | Entrées de données explicites, sans lecture du DOM | À refactoriser |
| Import BAL-JSON | `bal-json-import.js` et contrats existants | Conserver validation, aperçu et confirmation avant écriture | À extraire |
| Sync Notion | Edge Function `sync-culture-to-notion` | Consommer l'API existante, ne pas réimplémenter la sync côté navigateur | À examiner |

## Règles de migration

- Ne pas copier `tracker.js` en bloc : il mélange accès aux données, règles métier, état et DOM.
- Ne pas déplacer les nœuds DOM de l'ancienne interface vers la nouvelle.
- Ne pas copier les feuilles CSS historiques comme fondation du nouveau design.
- Conserver les contrats BAL-JSON et les fonctions backend utiles après vérification de leur version réelle.
- Chaque ligne passe à « récupéré » uniquement avec tests de comportement et vérification de parité.
- Aucun ancien module n'est supprimé tant que son équivalent n'est pas validé et que le retour arrière n'est pas documenté.

## Première tranche verticale

Catalogue des cultures en lecture seule :
1. vérifier le schéma réel et les colonnes nécessaires ;
2. définir les modèles et le port de lecture ;
3. écrire les tests du cas d'utilisation avant l'implémentation ;
4. implémenter l'adaptateur Supabase avec filtre organisationnel compatible RLS ;
5. afficher chargement, vide, erreur et résultats ;
6. vérifier les permissions et les états de session ;
7. comparer les résultats avec l'application existante.

## Progression

La progression globale sera recalculée à partir de phases pondérées et de livrables vérifiables. Les documents de cadrage ne comptent pas comme fonctionnalités livrées.


## Première passe réalisée — 2 décembre 2026

- Le shell indépendant est exécutable comme page statique et utilise des modules ES natifs.
- Le catalogue de démonstration présente code culture, type, matériel lié et état du matériel ; il ne prétend pas lire les données réelles.
- Six tests du filtre de catalogue couvrent recherche, états, combinaison des filtres, absence de mutation et entrées vides.
- Le schéma réel a été inspecté en lecture seule : `cultures` ne contient ni `name` ni `status`; l'état appartient au matériel lié.
- Les politiques SELECT de `cultures` et `materials` appliquent `private.is_org_member(organization_id)`.
- CI dédiée ajoutée ; le job a réussi sur le commit de correction du workflow, puis les derniers changements sont en attente de leur nouvelle exécution.


## Passe 2 — authentification et lecture réelle du catalogue

- Gateway Supabase Auth : lecture de session, abonnement aux changements, connexion, inscription, déconnexion et traitement d'un refresh token local invalide.
- Rattachement organisationnel réutilisé via l'Edge Function existante `claim-ba-labs` ; aucun ID d'organisation arbitraire n'est accepté par l'interface.
- Adaptateur de catalogue en lecture seule : pagination déterministe, filtre `organization_id`, filtre Mycology, lecture des matériels liés et des types de culture, projection vers un modèle d'interface stable.
- Les cultures historiques sans `metadata.domain` restent visibles uniquement dans Mycology, conformément à la règle existante de `tracker.js`.
- Couche application ajoutée : `createListCultures`. L'interface n'appelle plus directement l'adaptateur.
- États connexion, chargement, erreur et catalogue réel ajoutés. Le prototype ne présente plus les fixtures de démonstration.
- Aucune écriture Supabase, aucune migration SQL et aucun changement dans `batch-tracker/`.
- Tests ajoutés pour projection, relations manquantes/ambiguës, filtrage tenant, erreurs Supabase, session et use case. Le résultat CI du dernier commit reste à vérifier.


## Passe 3 — fiche culture et historique en lecture seule

- Fiche culture ouverte depuis le catalogue, avec conservation du filtre et retour au registre.
- Projection métier dédiée : identité de la culture, matériel lié, génération, date de démarrage et notes disponibles.
- Filiation affichée à partir de `parent_culture_id` : parent et cultures dérivées navigables.
- Historique consolidé à partir des tables existantes `events`, `observations` et `measurements`, trié par date décroissante.
- Requêtes détaillées limitées à l'organisation active et au domaine Mycology ; les références de culture respectent également la règle des anciennes lignes sans `metadata.domain`.
- Annulation logique des réponses devenues obsolètes lors d'un changement de navigation ou de session.
- Tests ajoutés pour projection, relations manquantes, activité chronologique, cas sans filiation, isolement organisationnel et domaine.
- Aucun changement de schéma, aucune écriture métier et aucune modification de l'ancien tracker.
- La validation CI du dernier commit et le test navigateur restent à obtenir.
