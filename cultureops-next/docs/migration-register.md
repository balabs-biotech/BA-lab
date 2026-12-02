# Registre de récupération et de migration

Ce registre distingue les fonctionnalités confirmées dans l'application actuelle des éléments qui restent à examiner. Une fonctionnalité n'est déclarée récupérée qu'après localisation du code, compréhension de ses dépendances, contrat explicite et test de parité.

| Domaine | Existant identifié | Action dans Next | État |
|---|---|---|---|
| Authentification / organisation | `getSession`, `claimBALabs`, `onAuthStateChange` dans `batch-tracker/tracker.js` | Gateway isolé, session, claim via Edge Function existante | Gateway implémenté ; parité et parcours navigateur à valider |
| Cultures | Table `cultures`, logique de création/lecture dans `tracker.js` | Catalogue Mycology en lecture seule | Contrat vérifié ; catalogue et fiche détaillée en lecture seule ; filiation et journal scientifique raccordés ; validation CI et navigateur en attente |
| Matériaux | Table `materials` et règles d'accès RLS | Jointure de lecture du matériel lié au catalogue cultures | Lecture liée intégrée au catalogue ; autres usages à extraire |
| Lots / étapes | Tables `batches`, `batch_stages`, `batch_inputs`, contrôles QC | Catalogue des lots puis fiche et étapes, lecture seule d'abord | Catalogue et fiche détaillée raccordés en lecture seule ; événements de lot chargés ; validation CI et navigateur en attente |
| Expériences | Tables `experiments`, `experimental_units` | Modèles et relations à cartographier | À examiner |
| Observations / mesures | Tables `events`, `observations`, `measurements`, `batch_performance_observations`, `variables`, `units` | Projection scientifique commune, puis lecture transversale par sujet | Projection commune cultures/lots implémentée ; lecture transverse et UI consolidée à poursuivre |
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


## Préparation de la passe 4 — production et lots

- Schéma inspecté en lecture seule pour `batches`, `batch_stages`, `batch_inputs`, `batch_qc_checks`, `batch_qc_templates`, `batch_substrate_profiles` et `batch_substrate_components`.
- Modèle identifié : un lot possède un code, un nom, un type, un statut, une étape courante, des dates, des quantités et des liens éventuels vers culture, matériel, protocole, lieu et environnement.
- Les étapes sont ordonnées par `sequence_no` et possèdent leur propre statut, dates de planification/démarrage/fin et notes.
- Les tables de lots et d'étapes disposent de politiques SELECT conditionnées par `private.is_org_member(organization_id)`. Les écritures exigent les règles writer existantes ; elles ne seront pas ouvertes dans ce premier module.
- Les données QC, composants de substrat et entrées de lots ont aussi été identifiées ; elles seront ajoutées à la fiche lot après validation du catalogue principal.
- Aucune donnée métier n'a été lue ni modifiée ; audit limité au schéma et aux politiques.


## Passe 4 — premier registre de production raccordé

- Module indépendant de domaine `batches` ajouté : projection pure des lots, comptage des étapes et filtres de recherche/statut.
- Cas d'utilisation `createListBatches` séparé de l'infrastructure.
- Adaptateur Supabase en lecture seule : pagination déterministe de `batches`, lecture des étapes par lots de 100 identifiants, filtrage explicite par `organization_id` et garde contre les réponses obsolètes.
- Interface Production raccordée au shell : résumé des lots, recherche, filtre de statut, étape actuelle, nombre d'étapes, quantité prévue et date de démarrage.
- Navigation depuis Cultures et retour vers Cultures ; les données de production sont réinitialisées lors d'un changement de session.
- Tests écrits pour projection, filtres, cas d'utilisation, isolement organisationnel, étapes et catalogue vide.
- Les politiques SELECT de `batches` et `batch_stages` utilisent `private.is_org_member(organization_id)`. Aucune opération d'écriture n'est exposée.
- Les détails de lot (entrées, substrat, contrôles QC et chronologie des étapes) restent à construire dans la passe suivante.
- CI du commit de cette passe à vérifier ; aucune validation navigateur réelle n'est encore revendiquée.


## Passe 5 — fiche détaillée des lots

- Ajout du modèle métier pur `batch-detail` : identité, étapes triées par séquence, entrées, contrôles qualité, profil de substrat, composants et observations de performance.
- Ajout du cas d'utilisation `get-batch-detail`, indépendant de Supabase et protégé contre les réponses obsolètes.
- Extension de l'adaptateur Supabase : lecture du lot par identifiant + organisation, puis chargement parallèle des étapes, entrées, contrôles QC, profils de substrat et observations de performance ; composants chargés uniquement si un profil existe.
- Tous les accès utilisent `organization_id` en plus des politiques RLS SELECT vérifiées ; un lot non visible dans l'organisation retourne `null`, sans lire ses dépendances.
- Interface de fiche lot raccordée au registre : informations générales, quantités, dates, étapes, formulation, entrées, contrôles qualité et mesures de rendement.
- Aucun formulaire de création ou modification ; aucune mutation SQL.
- Tests supplémentaires écrits pour le mapping métier, le cas d'utilisation, le chargement des dépendances, l'isolation organisationnelle et l'annulation des requêtes obsolètes.
- Contrôles de syntaxe des nouveaux modules ajoutés au workflow dédié.
- Validation CI du dernier commit toujours en attente côté GitHub Actions ; test navigateur authentifié non réalisé.


## Passe 6 — références de production lisibles

- La fiche lot résout les liens vers la culture, le matériel et les entrées provenant d'autres lots ou matériels en codes métier lisibles.
- Les identifiants UUID restent conservés dans le modèle pour les relations et la traçabilité ; ils ne sont plus utilisés comme libellés visibles.
- Les lectures complémentaires de cultures, matériels et lots sont filtrées par organization_id et par les identifiants effectivement référencés. Les listes vides ne déclenchent aucune requête inutile.
- Les références absentes ou non accessibles restent explicitement non résolues, sans divulguer l'existence d'une ressource d'une autre organisation.
- Tests ajoutés pour la projection des codes liés et le chargement des références en contexte organisationnel.
- Aucune modification de schéma, aucune écriture métier, aucun changement de l'application historique.
- Exécution CI à confirmer ; les workflows précédents sont encore en file d'attente GitHub Actions.


## Passe 7 — modèle scientifique commun

- Nouveau module pur `domain/activity/scientific-activity` : événements, observations textuelles, mesures instrumentées et observations de performance des lots sont projetés vers un même contrat.
- Le contrat conserve la provenance (`sourceType`), l'identifiant source, le code de variable/événement, la date, la valeur, la qualité et les détails de méthode/instrument.
- Tri chronologique décroissant déterministe ; les dates absentes ou invalides restent en fin de liste. Les sources ne sont ni fusionnées ni dédupliquées artificiellement.
- La fiche culture réutilise désormais cette projection au lieu de maintenir sa propre logique de fusion.
- La fiche lot expose également `activity` sur le même contrat, tout en conservant `performanceObservations` pour compatibilité avec son affichage existant.
- Tests ajoutés pour les quatre types de sources, l'ordre chronologique, la provenance, les valeurs/unités, les dates absentes et l'absence de mutation des entrées.
- Aucune migration SQL, aucune écriture Supabase et aucune modification du tracker historique.
- Limite de cette passe : les événements de lot ne sont pas encore chargés par le dépôt ; le modèle les accepte déjà, et le raccordement de la lecture organisationnelle sera une étape distincte.


## Passe 8 — événements de cycle de vie des lots

- Le dépôt Supabase des lots charge désormais les événements de la table `events` filtrés par `organization_id` et `batch_id`, en parallèle des autres dépendances de la fiche.
- La garde de requête obsolète couvre aussi cette lecture ; une réponse périmée interrompt la construction du dossier.
- La projection scientifique commune réutilise directement ces événements avec les observations de performance, sans fusionner les enregistrements ni perdre leur provenance.
- La fiche de lot affiche un journal scientifique unifié (événements + performances) à côté des étapes opérationnelles, au lieu de maintenir une seconde chronologie métier.
- Le test du dépôt vérifie la présence des événements et le filtre par organisation ; le test du domaine couvre déjà leur ordre et leur provenance dans le journal commun.
- Schéma inchangé, aucune écriture métier, aucune modification du tracker historique.
- Tests écrits : 58 ; exécution CI du dernier état et vérification navigateur authentifiée encore nécessaires.


## Passe 9 — mesures expérimentales rattachées aux lots

- Le schéma confirme que `observations` et `measurements` ne portent pas de `batch_id` direct : le rattachement passe par `experimental_units.batch_id` et/ou par `events.batch_id` via `event_id`.
- Le dépôt des lots charge désormais les unités expérimentales du lot, puis les observations et mesures associées à ces unités et aux événements du lot.
- Les lectures restent filtrées par `organization_id` et par les identifiants de relation issus du lot courant ; elles respectent les politiques SELECT RLS existantes.
- Les enregistrements récupérés par plusieurs chemins sont dédupliqués par identifiant source, sans fusionner les types de données.
- La projection métier de la fiche lot inclut maintenant les observations textuelles et mesures instrumentées dans le journal commun, en plus des événements et performances.
- Tests ajoutés pour la projection et les filtres relationnels du dépôt. Total estimé : 59 tests écrits ; exécution CI du dernier SHA encore en attente.
- Aucune modification SQL, aucune écriture métier, aucun changement de l'application historique.


## Passe 10 — libellés scientifiques et traçabilité des échantillons

- Le schéma réel confirme les catalogues de référence globaux `variables(code, label)` et `units(code, label)`, consultables par les rôles authentifiés via leurs politiques SELECT.
- Les dépôts de lots chargent les libellés par codes réellement présents dans les observations et mesures ; ces catalogues ne sont pas filtrés par `organization_id` car ils ne portent pas cette colonne.
- Les échantillons associés aux événements, observations et mesures sont chargés depuis `samples`, avec filtre explicite `organization_id` et identifiants référencés.
- La projection conserve les codes techniques pour l'interopérabilité, ajoute les libellés lisibles et affiche le code d'échantillon dans les détails de provenance.
- Les valeurs instrumentées utilisent le libellé d'unité quand il existe, avec repli sur le code brut si une référence manque.
- Tests ajoutés pour les libellés, les unités, le repli sur les codes, la lecture des échantillons et le filtrage organisationnel.
- Aucun changement de schéma, aucune écriture métier et aucune modification de `batch-tracker/`.
- Validation CI et navigateur authentifié toujours à confirmer.


## Passe 11 — journal scientifique transversal des cultures

- Le schéma confirme les liens directs `cultures.experiment_id` et `cultures.experimental_unit_id`, ainsi que les relations de `events`, `observations` et `measurements` vers les unités expérimentales, échantillons et événements.
- La fiche culture charge maintenant les échantillons liés par `samples.culture_id`, les unités expérimentales de la culture/expérience, puis les observations et mesures associées par culture, échantillon, événement ou unité.
- Les résultats qui arrivent par plusieurs relations sont dédupliqués par identifiant source ; l'ordre chronologique reste assuré par la projection de domaine.
- Les catalogues `variables` et `units` fournissent les libellés lisibles, sans perdre les codes techniques ; les codes d'échantillons apparaissent dans les détails de provenance.
- Toutes les lectures des données métier restent filtrées par `organization_id`. Les catalogues globaux ne sont lus que pour les codes présents et via les politiques SELECT existantes.
- Tests étendus sur les labels, les échantillons et le chemin par unité expérimentale. Aucune écriture, aucun changement SQL et aucune modification de `batch-tracker/`.
- CI et parcours navigateur authentifié à confirmer.


## Passe 12 — expériences et protocoles liés à une culture

- Inspection en lecture seule du schéma réel : `experiments` expose code/nom ; `protocol_versions` expose `protocol_id` et `version` ; `protocols` expose code/nom/type/description.
- Relation de la culture confirmée par les colonnes `experiment_id` et `protocol_version_id` ; la version de protocole est résolue vers son protocole parent.
- L'adaptateur charge les trois références par identifiant, avec filtre `organization_id` explicite et politiques RLS existantes.
- Le modèle métier expose une référence d'expérience et la version exacte du protocole appliqué ; une référence absente ou inaccessible reste `null`, sans supposer de relation.
- La fiche culture affiche le code et le nom de l'expérience, ainsi que le code, le nom et la version du protocole.
- Tests ajoutés pour le mapping du modèle et le chargement des références dans le même périmètre organisationnel.
- Aucune migration SQL, aucune écriture métier et aucun changement dans `batch-tracker/`.
- Résultat CI du dernier commit à vérifier ; le parcours navigateur authentifié reste à effectuer.


## Passe 13 — registre des expériences et protocoles (lecture seule)

- Nouveau cas d'usage applicatif et adaptateur Supabase dédiés au registre scientifique.
- Chargement paginé et filtré par `organization_id` pour `experiments`, `experimental_units`, `protocols` et `protocol_versions`.
- Les unités expérimentales sont reliées aux lots via `experimental_units.batch_id` et aux cultures via `cultures.experimental_unit_id` ; aucune colonne `culture_id` n'est supposée sur les unités.
- Les protocoles exposent leur type/description et leurs versions ordonnées, avec le contenu disponible pour consultation.
- Nouvelle vue de registre avec recherche textuelle, filtre expériences/protocoles, volumes d'unités et références de lots/cultures.
- Navigation directe depuis les unités vers les fiches de lots ou de cultures ; versions de protocole dépliables pour lire leur contenu intégral à la demande.
- Six tests ajoutés : projections et filtrage du domaine, validation du périmètre organisationnel et annulation des requêtes obsolètes du cas d'usage.
- Aucun schéma modifié, aucune écriture Supabase, aucun changement dans l'application historique.
- Exécution complète et CI du dernier état à confirmer ; validation navigateur authentifiée non réalisée.


## Passe 14 — détails expérimentaux et paramètres de protocoles

- Schéma Supabase vérifié sur `experiments`, `experimental_units`, `projects`, `protocols` et `protocol_versions` ; les champs `design`, `metadata` et `parameters` sont bien présents et conservés.
- L'adaptateur charge désormais les projets liés, les plans expérimentaux, les métadonnées d'unités et les paramètres structurés des versions de protocoles, avec filtre `organization_id` sur toutes les tables métier.
- Le modèle de domaine expose ces données sans propager les lignes Supabase brutes.
- L'interface permet de déplier le plan expérimental, les métadonnées d'une unité et les paramètres d'une version de protocole ; les contenus JSON sont échappés avant affichage.
- Trois tests d'adaptateur ajoutés : projection des champs confirmés, filtrage organisationnel, annulation d'une requête obsolète et validation du contexte d'organisation.
- Les politiques SELECT des quatre tables principales utilisent `private.is_org_member(organization_id)` ; les opérations d'écriture restent réservées aux politiques writer existantes.
- Aucun changement de schéma ni aucune écriture métier.
- Exécution complète de la suite et CI du nouveau commit à confirmer ; test navigateur authentifié toujours en attente.


## Passe 15 — traçabilité des protocoles réellement appliqués

- Les unités expérimentales exposent désormais les versions de protocoles appliquées au lot associé et à la culture issue de cette unité.
- Les relations suivent les clés existantes : `batches.protocol_version_id` et `cultures.protocol_version_id` ; aucune relation n'est supposée entre `experimental_units` et les protocoles.
- L'adaptateur récupère ces deux clés dans des lectures limitées à l'organisation, puis résout les versions et leurs protocoles à partir du référentiel déjà chargé.
- L'interface distingue la provenance de chaque version : lot ou culture.
- Les tests du domaine vérifient les deux filiations simultanées ; le test d'adaptateur vérifie les colonnes Supabase et la résolution des versions liées.
- Aucune écriture métier et aucune migration de schéma.
- Suite et CI à confirmer sur le dernier commit ; parcours navigateur authentifié toujours en attente.


## Passe 16 — fiches protocoles et traçabilité des versions

- Ajout d'une fiche protocole dédiée, ouverte depuis le registre scientifique.
- La fiche présente le code, le nom, le type et la description du protocole.
- L'historique des versions est affiché chronologiquement à partir de `created_at` ; la version la plus récente n'est pas qualifiée de « courante » en l'absence d'un indicateur métier explicite.
- Comparaison des paramètres structurés entre versions successives : valeurs modifiées, clés ajoutées et clés retirées. La comparaison est une projection pure du domaine.
- Traçabilité inverse : chaque version est reliée aux unités expérimentales qui l'utilisent via `batches.protocol_version_id` et `cultures.protocol_version_id`, en suivant le lien `cultures.experimental_unit_id`.
- Les références de lots et cultures sont navigables depuis la fiche protocole ; les identifiants sources restent conservés dans le modèle.
- Aucun schéma supposé pour un statut de version courante ; aucune migration SQL et aucune écriture métier.
- Tests de domaine ajoutés pour comparaison de paramètres et usages inverses. L'exécution complète CI du nouvel état reste à confirmer.


## Passe 17 — fiche détaillée d'expérience

- Ajout d'une fiche d'expérience dédiée depuis le registre scientifique.
- La fiche rassemble l'identité de l'essai, le projet associé, la date de création et le plan expérimental structuré.
- Les unités sont présentées individuellement avec répétition, traitement et métadonnées.
- Les liens vers les lots et cultures associés restent navigables depuis chaque unité ; les protocoles appliqués et leur version exacte sont rappelés.
- La sélection d'une fiche est une projection pure par identifiant ; aucun nouveau chargement direct ou requête supplémentaire n'est ajouté à l'interface.
- Aucun schéma modifié et aucune écriture métier.
- Test de domaine ajouté pour la sélection d'une expérience et le cas d'identifiant absent.


## Passe 18 — correction de la projection des usages de protocoles

- Correction d'un défaut de contrat : la projection calculait les usages inverses des versions de protocole, mais ne les exposait pas dans l'objet protocole retourné.
- La fiche protocole reçoit désormais systématiquement `usages`, y compris une liste vide lorsqu'aucune unité expérimentale liée n'est trouvée ; l'interface peut afficher son état vide sans erreur.
- Ajout d'un test de non-régression pour le cas sans usage. Le test existant vérifie déjà les usages liés aux lots et cultures.
- Aucun changement de schéma, aucune écriture Supabase et aucune modification de l'application historique.
- Exécution locale non disponible dans cet environnement ; CI du nouveau commit à vérifier avant de qualifier les tests de réussis.


## Passe 19 — journal scientifique des unités expérimentales

- Le registre expérimental charge les événements liés directement à `experimental_units.experimental_unit_id`.
- Les observations et mesures sont chargées par rattachement direct à l'unité et par rattachement à l'`event_id` des événements de cette unité ; les doublons sont éliminés par identifiant source.
- Chaque unité reçoit une projection chronologique unifiée : événements, observations textuelles et mesures instrumentées.
- Les codes de variables, valeurs brutes, unités brutes, valeurs normalisées, unités normalisées, méthode, instrument et état qualité sont conservés lorsqu'ils existent.
- Toutes les lectures restent filtrées par `organization_id`, sans mutation ni changement de schéma.
- Tests ajoutés en premier pour le mapping chronologique, la déduplication et le chargement organisationnel. Exécution locale non disponible ; CI à confirmer.


## Passe 20 — réparation du chargement réel du journal

- Correction du dépôt Supabase : les événements, observations et mesures sont désormais effectivement lus avant leur projection, au lieu d'être omis du chargement.
- Les lectures couvrent les rattachements aux unités expérimentales et aux cultures, ainsi que les liens par `event_id` ; les doublons sont fusionnés par identifiant.
- Les requêtes restent limitées à l'organisation et vérifient l'annulation de requête entre les lots de lectures.
- Mise à jour du contrat de test du domaine (journal vide explicite) et renforcement du test repository pour vérifier les filtres de rattachement réellement utilisés.
- Aucun schéma modifié et aucune donnée métier écrite. Exécution des tests et CI à confirmer.
