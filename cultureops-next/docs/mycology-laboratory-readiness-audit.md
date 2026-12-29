# Audit de préparation — CultureOps Mycology & Laboratory

Date de l'audit : 2026-12-29  
Branche de référence : `cultureops-next/rust-first`  
Périmètre : applications Web et Android, noyaux Rust, frontières produit et intégration.  
Hors périmètre : GreenTech, modification du schéma Supabase, données de production et déploiement.

## 1. Conclusion exécutive

Les deux produits disposent déjà d'un socle métier Rust significatif, mais leurs interfaces ne constituent pas encore des applications opérationnelles.

- **Mycology** : le noyau couvre les identités biologiques, espèces, souches, cultures, lignées, événements, échantillons et observations. Le code métier est concentré dans un seul fichier Rust de 2 104 lignes (10 modules de tests intégrés). Il reste à étendre le domaine aux opérations mycicoles de production et à le structurer avant d'exposer des cas d'usage complets.
- **Laboratory** : le noyau est plus découpé, avec des modules dédiés aux protocoles, expériences, exécutions, équipements, matières, lots, stocks, réservations, production, consommations, pertes et sorties. Des tests d'intégration existent pour les équipements, le catalogue de matières, les lots et les opérations de production.
- **Web** : les pages `apps/web/mycology/index.html` et `apps/web/laboratory/index.html` sont des pages de présentation statiques. Elles ne chargent aucun module applicatif JavaScript et leurs liens pointent vers des ancres de sections descriptives.
- **Android** : les modules Mycology et Laboratory définissent leur identité et leurs rubriques, mais délèguent l'affichage au `ProductShellActivity` générique. Aucun écran métier spécifique n'est implémenté dans leurs `MainActivity`.
- **Socle partagé** : les profils produits, capacités, politique d'accès, pont Rust natif, authentification Supabase et stockage SQLite disposent déjà de contrats et de code partagé. Leur présence ne prouve pas que les parcours métier Mycology/Laboratory sont raccordés de bout en bout.

**Décision : ne pas réécrire les noyaux existants. Construire les parcours applicatifs autour d'eux, compléter Mycology là où le modèle métier est insuffisant, et garder les frontières Mycology/Laboratory/GreenTech strictes.**

## 2. État vérifié par couche

| Couche | Mycology | Laboratory |
|---|---|---|
| Identité produit | Présente | Présente |
| Profil/capacités Rust | Présent | Présent |
| Noyau métier Rust | Présent : catalogue biologique, cultures, lignées, événements, échantillons, observations | Présent : mesures, protocoles, expériences, exécution, équipements, matières, lots, stocks et production |
| Tests du noyau | Tests intégrés au fichier principal | Tests unitaires et fichiers d'intégration dédiés |
| Web | Présentation statique, aucun parcours métier | Présentation statique, aucun parcours métier |
| Android | Shell générique et rubriques statiques | Shell générique et rubriques statiques |
| Pont Rust/Android | Infrastructure partagée présente | Infrastructure partagée présente |
| Authentification/session | Infrastructure partagée présente ; parcours produit à vérifier | Infrastructure partagée présente ; parcours produit à vérifier |
| Stockage local/synchronisation | Contrats et adaptateurs partagés présents ; flux produit à prouver | Contrats et adaptateurs partagés présents ; flux produit à prouver |
| Internationalisation UI | Non implémentée dans les pages produit | Non implémentée dans les pages produit |
| Tests E2E propres au produit | Aucun workflow dédié identifié dans l'arbre audité | Aucun workflow dédié identifié dans l'arbre audité |

## 3. Détail Mycology

### Déjà modélisé

- Identifiants typés pour espèces, souches et cultures.
- Catalogue biologique validant les références espèces/souches.
- Registre des cultures et validation de lignées.
- Événements biologiques horodatés.
- Échantillons, sous-échantillons et provenance.
- Observations qualitatives ciblant une culture ou un échantillon.
- Références de matières opaques, sans appropriation des entités Laboratory.
- Résolution des références biologiques dans l'adaptateur de relations inter-domaines.

### À compléter avant une application mycologique opérationnelle

Le noyau audité ne contient pas encore de modèles spécialisés explicites pour :

- formulation et préparation des substrats mycologiques ;
- inoculation et suivi des lots de spawn ;
- cycles d'incubation et de fructification ;
- chambres/salles et paramètres de culture associés ;
- contaminations comme événements qualifiés et décisions de quarantaine ;
- volées de fructification, récoltes successives, poids et rendements ;
- pertes de production, déclassements et clôture de cycle ;
- tâches opérationnelles récurrentes et alertes propres aux cultures.

Ces éléments doivent être conçus comme des concepts Mycology, et non ajoutés artificiellement au domaine Laboratory ou GreenTech.

## 4. Détail Laboratory

### Déjà modélisé

- Mesures numériques finies, variables, unités et provenance méthode/instrument.
- Protocoles immuables et versionnés.
- Expériences attachées à une version précise de protocole.
- Unités expérimentales et réplicats.
- Exécution des étapes, statuts et amendements auditables.
- Équipements et opérations associées.
- Catalogue de matières, lots reçus et dates de péremption.
- Mouvements de stock, réservations, allocations et consommations physiques.
- Lots de production, entrées, sorties et pertes.
- Relations validées avec les cultures et échantillons Mycology via la couche Application.

### À vérifier/compléter dans les parcours

- création et édition contrôlée des protocoles avec historique de versions ;
- planification et exécution guidée d'expériences ;
- saisie de mesures avec unités, méthode, instrument et horodatage ;
- gestion des équipements, maintenance et disponibilité ;
- réception, inventaire, réservation, consommation et rapprochement des stocks ;
- ordres de fabrication et dossiers de lots avec contrôles qualité ;
- export des dossiers scientifiques et piste d'audit consultable.

Le périmètre exact des formulaires et statuts doit suivre les invariants Rust existants, sans recréer une logique métier parallèle dans le front-end.

## 5. Socle commun et garde-fous

Les éléments suivants sont déjà visibles dans la branche auditée :

- profils produits indépendants pour Mycology, Laboratory et GreenTech ;
- capacités partagées limitées à l'authentification, au stockage local et à la synchronisation, plus la capacité métier propre au produit ;
- politique runtime refusant les capacités des autres domaines ;
- pont C ABI Rust et liaison JNI pour Android ;
- shell Android partagé ;
- adaptateurs de session Supabase et stockage SQLite ;
- architecture documentée autour de Supabase comme backend partagé, IndexedDB pour le Web et SQLite pour Android.

Garde-fous à maintenir :

1. Aucun identifiant d'organisation fourni par l'interface ne vaut autorisation.
2. Supabase Auth et RLS restent les autorités d'accès côté serveur.
3. Les opérations hors ligne restent isolées par utilisateur et organisation.
4. Le noyau Rust reste indépendant du DOM, de Supabase et des runtimes.
5. Mycology ne devient pas propriétaire des stocks ou équipements génériques Laboratory ; Laboratory ne devient pas propriétaire des identités biologiques.
6. Aucun changement de schéma ou de données Supabase de production dans cette phase sans migration testée et décision explicite.
7. GreenTech reste hors des changements fonctionnels de cette phase.



## 5 bis. Vérification du schéma Supabase et des adaptateurs

L'audit a également vérifié les migrations versionnées et les arbres des adaptateurs. **Le schéma partagé contient déjà des tables génériques utiles aux deux produits** : organisations/membres, organismes, souches, matériaux, emplacements, environnements, protocoles et versions, formulations, milieux, projets, expériences, unités expérimentales, cultures, échantillons, événements, résultats, mesures, observations, analyses et provenance. La migration de suivi de lots ajoute aussi `batches` et `batch_stages`.

Il ne faut donc pas conclure que la base est vide ou qu'il faut recréer ces tables.

En revanche, dans l'arbre Rust audité :

- `cultureops-supabase-adapter` contient surtout les adaptateurs de session/authentification et les intégrations environnementales/NASA POWER ; aucun adaptateur de persistance dédié aux agrégats Mycology ou Laboratory n'a été identifié.
- `cultureops-storage-sqlite` contient des stores pour la cultivation générique, les appareils/observations environnementales et les indices satellite ; aucun store dédié aux protocoles, expériences, équipements, lots de laboratoire, récoltes mycologiques ou cycles de fructification n'a été identifié.
- Les tables génériques existantes ne garantissent pas à elles seules une correspondance fidèle avec les invariants des registres Rust. Les mappings, transactions, RLS, conversions d'identifiants et tests de frontière restent à établir.

**Conséquence :** avant de connecter les écrans, il faut construire une matrice agrégat Rust ↔ table/colonnes Supabase ↔ store local ↔ cas d'utilisation. Réutiliser les tables existantes quand leur sémantique est adéquate ; créer une migration additive seulement pour les concepts réellement absents. Aucune migration de production n'est incluse dans cette tranche.

### Matrice initiale des correspondances

| Modèle métier | Schéma Supabase existant | État de correspondance |
|---|---|---|
| Catalogue espèces/souches Mycology | `organisms`, `strains` | Tables disponibles ; mapping Rust/UUID et adaptateur à écrire |
| Culture et lignée Mycology | `cultures`, `materials`, `material_relationships` | Tables disponibles ; invariants de génération et relations à faire respecter par les commandes |
| Événements biologiques | `events` | Table générique disponible ; typage des événements et payload à cadrer |
| Échantillons/sous-échantillons | `samples` | Table disponible ; règles de filiation à préserver |
| Observations et mesures | `observations`, `measurements`, `variables`, `units` | Tables disponibles ; mapping des codes, unités et provenance à établir |
| Protocoles Laboratory | `protocols`, `protocol_versions` | Tables disponibles ; la version Rust entière doit être mappée sans perdre l'identité de version |
| Expériences et réplicats | `projects`, `experiments`, `experimental_units` | Tables disponibles ; mapping des unités et références biologiques à établir |
| Formulations/milieux | `formulations`, `media`, `materials` | Tables disponibles ; vérifier la sémantique avant réutilisation |
| Lots de production et QC | `batches`, `batch_stages`, `batch_qc_checks`, `batch_qc_templates` | Workflow générique existant ; compatibilité avec les états et étapes Rust à vérifier |
| Équipements Laboratory | Aucune table équipement dédiée identifiée | Modèle de persistance à définir |
| Lots de matières et mouvements de stock Laboratory | Pas de tables dédiées identifiées dans les migrations examinées | Modèle additif à définir après comparaison avec `materials` et `batches` |
| Cycles mycicoles, volées et récoltes | Pas de tables spécialisées identifiées | Modèle Mycology à concevoir ; ne pas détourner les tables génériques sans preuve sémantique |

Cette matrice est un premier mapping structurel, pas une preuve de compatibilité transactionnelle. Les clés UUID côté base et les identifiants typés Rust doivent être convertis dans un adaptateur explicite, avec les contraintes d'organisation et les politiques RLS conservées.

## 6. Ordre de réalisation recommandé

### Phase A — Contrats et tests de parcours

- Cartographier les cas d'utilisation concrets de Mycology et Laboratory.
- Ajouter des tests de contrat pour chaque commande/lecture avant l'implémentation UI.
- Définir les DTO/ports applicatifs sans exposer directement les structures internes Rust.
- Prouver les relations entre domaines et les refus d'accès croisés.

### Phase B — Compléter le domaine Mycology

- Définir les agrégats substrat, inoculation, cycle de culture, chambre, récolte et pertes.
- Définir les états et transitions autorisés.
- Ajouter tests d'invariants, de chronologie, d'idempotence et de traçabilité.
- Ne pas modifier les modèles existants sans migration explicite.

### Phase C — Application Web opérationnelle

- Remplacer les pages de présentation par des espaces de travail réels.
- Authentification et sélection d'organisation.
- Navigation, tableaux, fiches, formulaires et historique.
- Adaptateur de stockage local IndexedDB et état de synchronisation.
- Français, anglais et arabe avec RTL ; préparer le mécanisme d'ajout de l'amazighe sans traductions fictives.

### Phase D — Android opérationnel

- Remplacer les rubriques statiques par les écrans métier.
- Réutiliser les mêmes contrats et invariants Rust.
- Brancher SQLite privé, session et synchronisation.
- Ajouter tests instrumentés et parcours utilisateur.

### Phase E — Validation et publication

- Tests Rust, Web, Android, RLS et synchronisation.
- Tests E2E des deux produits.
- Audit accessibilité, responsive et RTL.
- Vérification de non-régression GreenTech.
- Publication uniquement après validation des deux applications.

## 7. Validation CI observée

Sur le commit de référence audité `1fc882920723be3ba2b4fff8ae7a571dd8f57850`, les 21 checks GitHub Actions visibles sont terminés avec la conclusion `success`.

Cette réussite valide les contrôles déjà configurés sur ce commit. Elle ne démontre pas la complétude fonctionnelle de Mycology ou Laboratory : aucun workflow Web/Android E2E dédié à ces deux produits n'a été identifié dans l'arbre de fichiers examiné.

## 8. Première tranche de travail

Ordre immédiat proposé :

1. Construire les contrats d'application et les tests de parcours Laboratory, en réutilisant les modules Rust existants.
2. Concevoir les agrégats métier manquants de Mycology et écrire leurs tests avant leur implémentation.
3. Développer les deux interfaces Web connectées aux vrais cas d'utilisation.
4. Porter les parcours validés sur Android.
5. Ajouter les contrôles E2E propres aux deux produits.

Aucun changement fonctionnel ou de données n'a été effectué sur GreenTech ou Supabase pendant cet audit.
