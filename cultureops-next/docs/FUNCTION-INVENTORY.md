# Inventaire fonctionnel de l'ancien moteur CultureOps

Référence : `main` au commit `27e697f6a5c15683ebce6b93e906403ac78455d8`.  
Périmètre : `batch-tracker/tracker.js`, le pont BAL-JSON et les fonctions Supabase versionnées.

Cet inventaire sert à extraire les règles et contrats sans importer les dépendances DOM de l'ancien frontend. Les noms de tables et de RPC sont relevés dans le code et les migrations. La validation détaillée de chaque transition reste à compléter par des tests de caractérisation.

## 1. Constats structurels

| Élément | Mesure / constat |
|---|---|
| Moteur historique | `batch-tracker/tracker.js` |
| Taille du moteur | 273 633 octets ; 7 359 lignes au commit de référence |
| Couplage DOM repéré | 249 lignes comportant des accès `document.getElementById` ou `querySelector` |
| Tables Supabase appelées directement | 18 |
| RPC appelées par le moteur | 11 |
| Ponts globaux exposés par le moteur | 6 propriétés `window.BA_LABS_*` |
| Modèle de navigation historique | Manipulation et déplacement de nœuds DOM existants |
| Conclusion | Le fichier ne doit pas devenir le service de l'application Next ; ses fonctions doivent être caractérisées puis séparées |

Le nombre de lignes DOM est un indicateur de couplage, pas un décompte exact de toutes les dépendances indirectes.

## 2. Accès directs aux tables

| Table | Fonctions historiques repérées | Traitement dans CultureOps Next |
|---|---|---|
| `organization_members` | rôle du membre dans la classification des archives | Port de contexte/droits ; le serveur reste autorité |
| `protocols` | résolution de protocole | Capacité Protocols |
| `protocol_versions` | résolution de version de protocole | Capacité Protocols |
| `cultures` | synchronisation en attente, comparaison de lots, protocole de culture, filiation | Capacité Cultures ; lectures via dépôt explicite |
| `culture_data_consents` | consentements lors de la création de culture | Capacité Consents ; séparer acceptation contractuelle et consentement statistique |
| `batch_stages` | comparaison et détail de lot | Capacité Batches ; ordre et transitions selon les données persistées |
| `experimental_units` | comparaison de lots | Capacité Experiments |
| `experiments` | comparaison de lots | Capacité Experiments |
| `batches` | chargement de lot et détail de culture | Capacité Batches |
| `batch_qc_checks` | contrôles qualité dans le détail de lot et enregistrement de contrôle | Capacité Quality Control |
| `events` | détail de lot, recherche d'événements, statistiques | Capacité Activity Ledger ; historique à traiter comme journal |
| `units` | récolte, quantité prévue et référentiel des mesures | Capacité Units |
| `locations` | emplacements de lots | Capacité Places |
| `environments` | environnements rattachés aux emplacements | Capacité Environments |
| `variables` | référentiel de variables de mesure | Capacité Measurements |
| `measurements` | statistiques | Capacité Measurements |
| `materials` | filiation biologique | Capacité Materials / Lineage |
| `plant_cultures` | enregistrement de culture végétale | Module GreenTech |

**Règle de migration :** l'interface n'effectue pas ces requêtes directement. Les adaptateurs de dépôts concentrent les accès, les sélecteurs et la normalisation. Il faut conserver les filtres organisationnels et vérifier les politiques RLS correspondantes. Le fait qu'une donnée soit affichée dans un secteur ne prouve pas, à lui seul, qu'elle est isolée par secteur au niveau de la base.

## 3. RPC métier identifiées

| RPC | Point d'appel historique | Intention observable / contrainte à préserver |
|---|---|---|
| `create_culture_with_generation` | création de culture | création atomique de culture et de sa filiation à partir d'un matériel parent |
| `create_batch_with_stages` | création de lot | création d'un lot avec les étapes adaptées à sa catégorie |
| `advance_batch_stage` | avancement d'étape | passage conditionnel basé sur l'étape attendue ; ne pas simuler la transition dans le client |
| `release_batch` | libération de lot | décision de libération selon les contrôles qualité côté base |
| `record_batch_harvest` | récolte | enregistrement serveur de la quantité récoltée et de son événement |
| `move_batch_to_location` | déplacement de lot | déplacement via RPC métier plutôt qu'une mutation directe arbitraire |
| `record_manual_measurement` | nouvelle mesure | écrit l'événement et la mesure dans une opération atomique |
| `record_manual_observation` | nouvelle observation | écrit l'événement et l'observation dans une opération atomique |
| `record_biological_operation` | opération biologique | enregistrement tracé d'une opération et de ses éléments de filiation |
| `get_biological_domain_admin_context` | panneau de classification admin | contexte d'archives à classifier réservé aux profils habilités |
| `classify_legacy_biological_domain` | classification d'archive | décision owner/admin auditée et non modifiable par simple saisie client |

Les noms des RPC sont relevés dans les appels de `tracker.js`. Le détail des arguments et des retours doit être extrait des signatures SQL et documenté dans des contrats TypeScript générés ou vérifiés contre les migrations. Ne pas inférer les signatures depuis les seuls formulaires.

## 4. Authentification et organisation

Le moteur actuel :

- récupère la session Supabase ;
- rattache l'utilisateur au contexte organisationnel BA Labs ;
- charge les référentiels en fonction du secteur actif ;
- invalide les opérations asynchrones obsolètes au moyen d'une révision d'état d'authentification ;
- efface les caches et sélections locales après déconnexion ;
- émet les événements DOM `ba-labs-organization-ready` et `ba-labs-organization-cleared`.

Le nouveau contrat doit remplacer ces événements globaux par un état de session/context explicite. Un changement d'organisation ou de session doit annuler les chargements, invalider les sélections et empêcher une réponse tardive d'écrire dans le contexte devenu obsolète.

Ne pas utiliser `organization_id` reçu de l'interface comme preuve d'accès. La base et les fonctions authentifiées restent responsables de l'autorisation.

## 5. Pont BAL-JSON

Fichiers vérifiés :

- `batch-tracker/bal-json-import.js`
- `schemas/bal-json/v1/record.schema.json`
- `schemas/bal-json/v1/measurement.schema.json`
- `schemas/bal-json/v1/observation.schema.json`
- `supabase/functions/bal-json-ingest/index.ts`
- migrations d'ingestion atomique et de résolution/classification de domaine.

Le flux à conserver :

1. l'utilisateur récupère un contexte et un prompt depuis CultureOps ;
2. il transmet ses notes à un LLM généraliste, sans accès à la base ;
3. il colle un objet JSON unique ;
4. l'application valide le contrat puis présente une prévisualisation ;
5. l'utilisateur confirme explicitement ;
6. la fonction Edge vérifie le JWT, le schéma, l'organisation, les références et le domaine ;
7. la RPC PostgreSQL réalise l'écriture atomique et idempotente ;
8. les enregistrements importés restent bruts et non révisés jusqu'à contrôle.

Garde-fous vérifiés dans la fonction Edge :

- méthode HTTP POST uniquement, OPTIONS pour CORS ;
- corps limité à 64 000 octets ;
- schémas JSON v1 et formats validés côté serveur ;
- session vérifiée via `auth.getUser()` ;
- organisation et ancres biologiques vérifiées ;
- domaine résolu à partir des ancres persistées, pas à partir d'une affirmation du JSON ;
- contrôle des variables autorisées selon le secteur ;
- contrôle de dimension des unités ;
- écriture finale via `ingest_bal_json_record` ;
- idempotence sur `(organization_id, record_id)` et empreinte du payload : doublon identique reconnu, payload différent rejeté.

**Décision :** réutiliser le contrat et la fonction Edge existants ; remplacer l'interface DOM de l'import. Ne pas implémenter un deuxième chemin d'écriture BAL-JSON côté React.

## 6. Filiation et visualisations

### Filiation biologique

Le chargement historique lit les cultures et matériels de l'organisation, retrouve les ancêtres via `parent_culture_id`, les matériels parents via `parent_material_id`, et explore les descendantes en largeur avec un plafond de 200 descendantes et une garde de profondeur/cycle.

Le modèle d'entrée de la nouvelle visualisation doit être un objet de données typé (nœuds, relations, rôle, génération, limites de données), pas une liste de boutons HTML. La liste textuelle accessible reste une alternative même en l'absence de PixiJS/WebGL.

### Journal d'activité

Le moteur lit des événements pour les historiques et les statistiques. Les composants du journal doivent recevoir une liste normalisée et horodatée ; ils ne doivent pas analyser le DOM ni reconstituer la provenance à partir de texte rendu.

### Visualisations sectorielles

- Mycology : filiation et chronologie.
- Laboratory : étapes et procédé de lot.
- GreenTech : contexte environnemental et signature climatique.

Les visualisations sont des projections des données métier, jamais leur source de vérité. Toute valeur/liaison affichée doit être liée à un champ de données réel et daté.

## 7. Interfaces globales historiques à supprimer à terme

Le moteur expose aujourd'hui six hooks globaux :

- `BA_LABS_GET_ORGANIZATION_ID`
- `BA_LABS_GET_BAL_JSON_CONTEXT`
- `BA_LABS_IMPORT_BAL_JSON`
- `BA_LABS_GET_DOMAIN_ADMIN_CONTEXT`
- `BA_LABS_CLASSIFY_LEGACY_DOMAIN`
- `BA_LABS_REFRESH_EXPERIMENTAL_DATA`

Ils servent de surface de compatibilité entre scripts du frontend historique. Le nouveau front ne les consommera pas. Ils seront remplacés par des services importables et typés, avec des tests, avant tout retrait de l'ancien code.

## 8. Ordre d'extraction conseillé

1. Contrat de session et contexte organisationnel.
2. Dépôts en lecture pour référentiels et cultures.
3. Fiche de culture et filiation.
4. Historique des observations et mesures.
5. Opérations d'écriture atomiques mesure/observation.
6. Lots et transitions de cycle de vie.
7. BAL-JSON (réutilisation de l'Edge Function, port et états de résultat).
8. Expériences, protocoles, contrôle qualité et visualisations sectorielles.

Cet ordre évite de commencer par les parties les plus difficiles à fiabiliser tant que le contexte de session et les lectures de base ne sont pas stables.

## 9. Travaux restant à prouver

- Extraire les signatures SQL complètes pour chaque RPC listée et les comparer aux appels existants.
- Vérifier les règles RLS de chaque table lue par le nouveau frontend.
- Écrire les tests de caractérisation de chaque cas d'utilisation.
- Créer des fixtures anonymisées représentatives des cas réels.
- Tester les refus d'accès, les changements d'organisation en plein chargement et les sessions expirées.
- Effectuer les tests d'écriture uniquement sur le Supabase local ou un environnement non-production.


## 10. Bootstrap d'organisation — contrainte vérifiée en production

Inspection du projet Supabase BALabs le 2 décembre 2026 :

- le projet est actif et sain ;
- la fonction Edge `claim-ba-labs` est active en version 10 avec vérification JWT activée ;
- elle vérifie l'identité de l'appelant avec `auth.getUser()` ;
- elle retourne l'organisation `BA-LABS` et le rôle existant si l'utilisateur en est déjà membre ;
- sinon, son comportement de bootstrap est réservé à un compte administrateur explicitement autorisé dans le code de la fonction.

**Conséquence :** cette fonction n'est pas un mécanisme général d'invitation, d'adhésion ou de création d'organisation pour tous les utilisateurs. Le nouveau frontend la réutilise sans élargir ses droits. Un refus de cette fonction reste un refus d'accès ; l'interface ne doit jamais tenter de contourner ce refus en écrivant directement dans `organization_members`.

Le flux de session mis en place dans CultureOps Next :

1. Supabase Auth émet un état de session ;
2. l'adaptateur appelle `auth.getUser()` pour une vérification réseau de l'identité ;
3. le cas d'utilisation appelle `claim-ba-labs` ;
4. la réponse est validée contre un contrat fermé : rôle connu, organisation `BA-LABS`, identifiant UUID et état unique (`created` ou `already_member`) ;
5. le contrôleur de session ne publie le contexte que si sa révision est toujours la plus récente ;
6. déconnexion, arrêt du contrôleur ou nouvelle connexion invalident les résultats asynchrones précédents.

Fichiers de la nouvelle application :

- `src/domain/auth/user.ts`
- `src/domain/auth/organization.ts`
- `src/application/ports/authentication.ts`
- `src/application/auth/establish-organization-context.ts`
- `src/application/auth/auth-session-controller.ts`
- `src/infrastructure/supabase/client.ts`
- `src/infrastructure/supabase/authentication-adapter.ts`
- `src/app/bootstrap/create-runtime.ts`

Les tests couvrent les réponses mal formées, les rôles inconnus, l'échec de vérification, les refus du bootstrap, la déconnexion pendant un appel en cours et l'arrivée désordonnée de deux connexions. Ils doivent encore être exécutés dans CI ; leur présence dans le dépôt n'est pas une preuve de passage.

**Travail serveur distinct à planifier avant ouverture multi-utilisateur :** définir un vrai workflow d'invitation/adhésion, les rôles autorisés à inviter, la validation côté serveur, l'audit, les tests inter-organisations et les protections contre l'auto-élévation. Ce chantier ne fait pas partie du portage de l'interface et ne doit pas être improvisé dans React.
