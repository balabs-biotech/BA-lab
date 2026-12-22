# CultureOps Next — référentiel de progression pondéré

**Référence :** commit `8100e866ee40ed50ecce92a9c099d2736908c40a` sur `cultureops-next/rust-first`  
**Date de référence :** 6 décembre 2026  
**Statut :** base de mesure auditable ; les poids sont fixes jusqu'à décision architecturale explicite.  
**Dernière validation CI complète vérifiée :** commit de tête PR `dd450341b7443023300934904f3acb5b8110a230` (14 décembre 2026). GitHub Actions **CultureOps Rust Core** (run `49406646599`) et **CI** générale (run `49406646767`) ont tous deux terminé avec succès. Le workspace Rust a exécuté **936 tests répartis sur 19 suites**, tous réussis ; formatage et Clippy sont réussis. Les 13 jobs de la CI générale sont réussis, dont le job `cultureops-rust` configuré pour Rust `1.77.0`, les tests E2E authentifiés et le replay des migrations Supabase. Cette validation ne signifie ni déploiement, ni fusion, ni modification du schéma ou des données Supabase. La PR #438 reste ouverte, en brouillon et non fusionnée. La référence de calcul des jalons ci-dessous demeure celle du 6 décembre ; ces pourcentages ne sont pas recalculés par la seule réussite CI.

Ce document remplace les anciennes estimations non traçables. Il sert de référence unique pour recalculer les pourcentages à chaque tranche.

## 1. Ce que mesure le pourcentage

Le pourcentage mesure la part des jalons architecturaux acceptés qui est effectivement réalisée dans CultureOps Next. Il ne mesure ni le temps passé, ni le nombre de lignes, ni le nombre de fichiers.

Un jalon est compté comme terminé uniquement si son implémentation est présente dans la branche Next et si les validations pertinentes existent. Une décision d'architecture, un inventaire historique, un contrat seulement documenté ou une fonctionnalité présente uniquement dans l'ancienne application ne valent pas une intégration terminée.

Les façades de compatibilité dans `cultureops-core` sont considérées comme transitoires : elles permettent la continuité, mais ne prouvent pas que la séparation architecturale est achevée.

Les pourcentages de chaque bloc sont calculés par jalons de poids égal à l'intérieur de ce bloc. Les poids globaux des blocs sont ceux du tableau ci-dessous et totalisent exactement 100 points.

## 2. Poids fixes de l'architecture cible

| Bloc architectural | Poids global |
|---|---:|
| Kernel Rust | 8 |
| Mycology | 12 |
| Laboratory | 14 |
| Green Tech | 9 |
| Application | 10 |
| SQLite Android | 6 |
| Synchronisation hors ligne | 10 |
| Supabase | 8 |
| Données satellitaires et environnementales historiques | 6 |
| OSINT historique | 3 |
| IndexedDB Web | 4 |
| Runtime Android et Web | 5 |
| Interfaces Next | 5 |
| **Total** | **100** |

Justification de la pondération : les domaines métier et l'orchestration portent les règles et les parcours fonctionnels centraux ; stockage et synchronisation portent la persistance multi-appareil et le fonctionnement hors ligne ; backend, runtimes, interfaces et capacités historiques représentent les couches d'intégration et de livraison. Les données satellitaires et OSINT sont isolées de Green Tech pour que la présence d'un contrat environnemental générique ne fasse pas artificiellement progresser les intégrations historiques.

Ces poids ne changent pas parce qu'un bloc avance ou prend du retard. Ils ne peuvent être modifiés qu'en cas de changement explicite du périmètre architectural, avec historique de l'ancienne et de la nouvelle pondération.

## 3. Jalons de calcul par bloc

### Kernel Rust — 4 jalons

1. Identifiants neutres utilisateur, organisation et requête.
2. Contexte applicatif sans privilège implicite.
3. Référence opaque et versionnée, validée.
4. Crate indépendant, tests et absence de dépendance plateforme/infrastructure.

État : **4/4**. Sources : `crates/cultureops-kernel/src/lib.rs`, ADR-009 et ADR-010 dans `docs/architecture-decisions.md`.

### Mycology — 15 jalons

Le dénominateur est celui de la checklist d'extraction Mycology déjà suivie dans `architecture/mycology-extraction-plan.md`. Elle contient 15 cases d'acceptation/migration, dont 12 terminées à la référence. Le résultat de cette checklist est donc 12/15.

Attention : ce ratio mesure l'extraction documentée, pas la complétude de toutes les fonctions mycologiques imaginables. La façade de compatibilité `CultureRegister` et la résolution de référence matériau restent des points ouverts.

État : **12/15**.

### Laboratory — 10 jalons

1. Mesures numériques et validation des unités.
2. Définitions de protocoles versionnées.
3. Expériences et unités expérimentales.
4. Exécutions de protocoles et résultats.
5. Historique d'état, amendements et progression dérivée.
6. Catalogue des matériaux et lots.
7. Mouvements de stock, réservations et allocations.
8. Production, entrées et sorties.
9. Équipements et opérations de laboratoire.
10. Retrait des façades et règles métier transitoires encore dans Core.

État : **9/10**. Les jalons 1 à 9 sont validés dans `cultureops-laboratory`. Le crate possède les registres de mesures, protocoles, expériences, matériaux/lots, mouvements, réservations, allocations, production et équipements. Les invariants de stock couvrent notamment solde non négatif, chronologie, disponibilité, libération et rattachement à une opération. Pour la production, `ProductionInputRegister`, `ProductionOutputRegister`, `ProductionConsumptionRegister`, `ProductionLossRegister` et `ProductionYield` relient intrants, sorties, pertes, allocations et mouvements physiques. Le registre canonique refuse qu'un mouvement consommé correspondant à une allocation active soit omis des consommations enregistrées (`MovementNotRegistered`). `ProductionBatchReport` clôture un lot uniquement lorsque l'opération est `Completed`, valide la généalogie des consommations et calcule le rendement à partir des entrées, sorties, pertes, stock et lots. Le test intégré `production_batch_report_closes_a_completed_operation_with_reconciled_genealogy` vérifie le rapprochement 3,0 kg d'entrée = 2,0 kg de sortie + 1,0 kg de perte. Le domaine équipements comprend un catalogue d'équipements typés, un historique append-only d'utilisation et d'entretien, la validation des références et de la chronologie, des échéances configurables de calibration/maintenance, le calcul des échéances échues non satisfaites et un rapport opérationnel cohérent à une date donnée. Les rapports excluent les opérations futures par rapport à leur instantané. Les tests d'intégration couvrent notamment doublons, références inconnues, régression temporelle, mutations refusées sans altération, échéances, clôture par opération correspondante et instantanés historiques. Validation GitHub Actions sur le commit `73eb89977844df2a754708ba444d512d56b01282` : **CultureOps Rust Core** run `48917062966` réussi et **CI générale** run `48917062988` réussie. Le seul jalon Laboratory restant est le retrait des façades et règles métier transitoires encore dans Core (10).

### Green Tech — 7 jalons

1. Crate autonome et frontière de dépendance.
2. Contrat d'observation externe avec provenance, période, résolution et qualité.
3. Registre complet des sites et contrats de capteurs/IoT.
4. Collecte et lecture historique NASA POWER.
5. Catalogue et traitement Sentinel-2, MODIS et données de télédétection.
6. Intégration, cache et validation de provenance dans les adaptateurs.
7. Audit OSINT environnemental achevé et capacités historiques identifiées.

État : **4/7**. Le crate, les contrats d'observation externe et le registre de sites/capteurs/IoT sont implémentés. Les sites valident leurs coordonnées et leur unicité ; les capteurs référencent un site, déclarent leurs paramètres et bornent leur cycle de vie ; les relevés de télémétrie valident le capteur, le paramètre déclaré, la valeur, l'unité, l'unicité et la date d'observation dans le cycle de vie du capteur. Le jalon 4 (collecte et lecture historique NASA POWER) est désormais validé : l'adaptateur construit une requête Daily Point, utilise un transport HTTP natif `ureq` avec timeout borné, décode les séries quotidiennes et leurs unités, marque les valeurs fournisseur `-999` en `NoData`, résout les sites, exclut les jours UTC partiels et alimente le port applicatif. Le test `nasa_power_provider_ingests_and_persists_real_decoded_daily_series` vérifie le parcours provider → ingestion applicative → transaction SQLite → relecture, y compris la conservation de la qualité `NoData`. Les tests du workspace et Clippy ont réussi sur le commit `758e7637b927ce28fc02b1fe175949115f625645` (workflow Rust Core run `49652384206`; job `cultureops-rust` de la CI générale run `49652384186`). Les jalons catalogue Sentinel-2/MODIS, intégration/cache/provenance multi-adaptateurs et audit OSINT restent ouverts. L'audit OSINT demeure ouvert et ne peut être déclaré absent sur la seule base des fichiers inspectés.

### Application — 8 jalons

1. Crate indépendant qui ne dépend que du Kernel.
2. Port de résolution de références biologiques.
3. Résolution en lot sans résultat partiel.
4. Contrats opaques de relations inter-domaines.
5. Validation typée des relations et invariants exacts culture/échantillon.
6. Adaptateur concret de résolution branché dans la composition applicative cible.
7. Cas d'usage orchestrés avec transactions et autorisation.
8. Retrait des politiques et façades transitoires de Core.

État : **7/8**. Les contrats et validations sont présents dans Application. Les adaptateurs concrets Mycology (Culture/Sample) et Laboratory (catalogue matériaux) sont implémentés dans `cultureops-application-adapters`, hors des crates métier. Le cas d'usage complet Mycology → Application → Laboratory/mesures → SQLite est maintenant exercé avec le vrai `MycologyBiologicalReferenceResolver`, le `SqliteLocalStore` comme Unit of Work, une autorisation positive, un refus d'autorisation avant résolution/écriture, un commit durable et un rollback après append. Les workflows Rust dédiés et workspace ont réussi sur le commit `b1bb2488c42d6bdec1f7b231b5e8b3ce1181eef7`. Le retrait des politiques/façades transitoires de Core reste ouvert.

### SQLite Android — 6 jalons

1. Crate SQLite dédié avec schéma versionné et migrations.
2. Isolation persistante par utilisateur et organisation.
3. Historique typé des mesures avec append-only et révisions.
4. Outbox durable et ordre d'enqueue stable.
5. Tentatives, leases, conflits et reprise après réouverture, couverts par tests.
6. Adaptateur découplé de Core et branché dans le runtime Android cible.

État : **5/6**. L'adaptateur possède déjà un schéma versionné, des migrations, l'isolation de scope, l'historique des mesures et une outbox avec leases et résolution de conflits. Il dépend encore de Core et n'est pas branché dans un runtime Android livré.

### Synchronisation hors ligne — 6 jalons

1. Identité stable des opérations, payloads versionnés et digest.
2. Négociation des capacités et validation des enveloppes.
3. Outbox locale durable, retries, claims et conflits.
4. Worker de synchronisation réellement exécuté par les runtimes cibles.
5. Adaptateur serveur transactionnel idempotent, authentifié et testé sur le backend réel.
6. Parcours d'intégration complet Android/Web/serveur, y compris reprise et conflits.

État : **3/6**. Les contrats Core, la négociation et l'outbox SQLite sont implémentés et testés. Les contrats du worker et du serveur sont documentés, mais les runtimes et l'adaptateur serveur ne sont pas encore livrés.

### Supabase — 5 jalons

1. Crate/adaptateur backend dédié.
2. Authentification et contexte de session vérifié.
3. Autorisation transactionnelle et intégration RLS vérifiée.
4. Application idempotente des opérations et reçus persistants.
5. Tests d'intégration sur environnement backend approuvé.

État : **0/5** pour l'adaptateur Next. Le projet Supabase historique continue d'exister, mais le design PostgreSQL documenté n'est pas une implémentation. Aucune migration de schéma ou modification de données n'est autorisée par ce référentiel.

### Note technique Sentinel-2 JP2 — limite du décodage fenêtré

Le décodeur JP2 natif préserve les échantillons 16 bits, applique les métadonnées STAC de calibration et refuse les scènes dépassant le budget mémoire. Il ne constitue toutefois pas un décodeur fenêtré : l'API publique de `dicom-toolkit-jpeg2000 0.5.0` expose `Image::decode`, `decode_native` et `decode_into`, qui reconstruisent l'image entière. `DecodeSettings::target_resolution` est une indication de résolution de sortie, pas une fenêtre spatiale/ROI ; elle ne peut donc pas être utilisée pour prétendre calculer un NDVI pleine résolution sur une AOI.

Conséquence : le chemin fenêtré Sentinel-2 reste limité au GeoTIFF via `Sentinel2GeoTiffWindowDecoder`. Le chemin JP2 reste protégé par `Sentinel2RasterDecodeLimits` et doit refuser les grandes scènes plutôt que contourner la limite ou produire silencieusement un NDVI sous-échantillonné. La suite correcte est soit un vrai décodeur JPEG 2000 avec API ROI/tuiles vérifiée, soit un fournisseur de traitement qui retourne un raster découpé/COG géoréférencé avec provenance vérifiable. Aucun jalon ni pourcentage n'est crédité par cette note.

### Données satellitaires et environnementales historiques — 5 jalons

1. Lecture historique des observations NASA POWER.
2. Import planifié NASA POWER.
3. Recherche de scènes Sentinel-2 avec catalogue disponible.
4. Aperçu NDVI et comparaison temporelle avec provenance et limites de résolution.
5. Couches MODIS/NASA GIBS et distinction explicite des résolutions.

État : **1/5** dans Next. Le jalon 1 (lecture historique NASA POWER) est validé : l'adaptateur Daily Point effectue la requête HTTP, décode les séries quotidiennes et unités, traite les valeurs fournisseur `-999` en `NoData`, résout les sites, exclut les jours UTC partiels et alimente l'ingestion applicative. Le test `nasa_power_provider_ingests_and_persists_real_decoded_daily_series` vérifie le parcours provider → ingestion → transaction SQLite → relecture. Le jalon 2 (import planifié) reste ouvert : `EnvironmentalRefreshSchedule` fournit une politique déterministe d'échéance, mais aucun worker/scheduler relié à l'adaptateur et à la persistance des succès n'est démontré. Les jalons 3 à 5 (recherche effective de scènes, aperçu NDVI/comparaison temporelle depuis des assets raster, couches MODIS/GIBS intégrées) restent ouverts : les contrats de catalogue, métadonnées d'assets et calculs NDVI/NDMI sont présents, mais ils ne prouvent pas une chaîne opérationnelle de recherche, téléchargement, décodage raster et restitution. L'inventaire historique reste documenté dans `architecture/green-tech-legacy-inventory.md`.

### OSINT historique — 4 jalons

1. Inventaire complet des écrans et sources de l'ancienne application.
2. Inventaire des appels réseau, fonctions Edge, tâches planifiées et services externes.
3. Définition des sources et du modèle de provenance/veille réellement utilisés.
4. Réimplémentation et tests dans le périmètre Green Tech ou un sous-module explicitement propriétaire.

État : **0/4**. L'audit existant est partiel et reste ouvert. Zéro signifie qu'aucun jalon d'intégration OSINT Next n'est validé, pas que l'ancienne application n'a jamais eu de fonction de veille.

### IndexedDB Web — 4 jalons

1. Crate/adaptateur IndexedDB dédié.
2. Isolation des données par utilisateur et organisation.
3. Persistance locale et outbox hors ligne conforme aux contrats communs.
4. Tests navigateur de migration, reprise, isolation et intégrité.

État : **0/4**. Aucun adaptateur IndexedDB n'est présent dans le workspace Next.

### Runtime Android et Web — 5 jalons

1. Liaison du noyau Rust dans Android natif.
2. Liaison du noyau Rust dans le navigateur.
3. Cycle de vie, stockage sécurisé de session et gestion des erreurs par plateforme.
4. Tests d'intégration sur appareils/ navigateurs cibles.
5. Publication candidate et validation des parcours de lancement.

État : **0/5**. Les plateformes cibles sont décidées par ADR-005, mais les runtimes ne sont pas implémentés.

### Interfaces Next — 5 jalons

1. Structure applicative web/mobile et navigation.
2. Parcours Mycology.
3. Parcours Laboratory.
4. Parcours Green Tech, cartographie et données environnementales.
5. Parcours transversaux, accessibilité et tests utilisateurs.

État : **0/5**. Aucun parcours d'interface CultureOps Next n'est livré dans ce workspace.

## 4. Calcul du global

Pour chaque bloc :

`Progression du bloc = jalons terminés / jalons totaux × 100`

Pour le projet :

`Global = somme(poids du bloc × progression du bloc) / 100`

Les valeurs non arrondies sont utilisées pour le calcul ; l'affichage est arrondi à une décimale. Un bloc à 0 % signifie que ses jalons Next ne sont pas livrés, même si une capacité existe dans l'application historique.

## 5. État calculé à la référence

| Bloc architectural | Poids | Jalons | Progression | Contribution au global |
|---|---:|---:|---:|---:|
| Kernel Rust | 8 | 4/4 | 100,0 % | 8,00 |
| Mycology | 12 | 12/15 | 80,0 % | 9,60 |
| Laboratory | 14 | 9/10 | 90,0 % | 12,60 |
| Green Tech | 9 | 4/7 | 57,1 % | 5,14 |
| Application | 10 | 7/8 | 87,5 % | 8,75 |
| SQLite Android | 6 | 5/6 | 83,3 % | 5,00 |
| Synchronisation hors ligne | 10 | 3/6 | 50,0 % | 5,00 |
| Supabase | 8 | 0/5 | 0,0 % | 0,00 |
| Données satellitaires et environnementales historiques | 6 | 1/5 | 20,0 % | 1,20 |
| OSINT historique | 3 | 0/4 | 0,0 % | 0,00 |
| IndexedDB Web | 4 | 0/4 | 0,0 % | 0,00 |
| Runtime Android et Web | 5 | 0/5 | 0,0 % | 0,00 |
| Interfaces Next | 5 | 0/5 | 0,0 % | 0,00 |
| **Global pondéré** | **100** | — | — | **55,29 %** |

Le global affiché est donc **55,3 %** au dernier recalcul (calcul non arrondi : 55,292857 %). Green Tech passe de 3/7 à 4/7, soit +1,29 point global ; Laboratory reste à 9/10. Les poids et dénominateurs restent inchangés. Il s'agit d'un indicateur de couverture des jalons architecturaux définis ici, pas d'une mesure du temps restant ou d'une prédiction de date de livraison.

## 6. Règles de mise à jour

- Ne jamais modifier les poids pour améliorer artificiellement le global.
- Ne cocher un jalon qu'avec une preuve dans le code, les tests ou une validation d'intégration adaptée.
- Un test unitaire seul ne valide pas un adaptateur de production ; une documentation seule ne valide pas une intégration.
- Garder les fonctionnalités historiques distinctes des fonctionnalités Next.
- Recalculer le global après chaque changement de statut, avec les mêmes poids et le même dénominateur.
- Si un jalon est subdivisé, conserver son poids total et documenter la subdivision avant de recalculer.
- Conserver le SHA de référence pour que les chiffres puissent être reproduits.


### Suivi interne du jalon 4 — worker de synchronisation (non comptabilisé)

Le jalon 4 reste officiellement ouvert tant que le worker complet n'est pas exécuté et validé dans les runtimes cibles. Pour suivre le chantier sans modifier le dénominateur officiel, l'implémentation est suivie en cinq sous-étapes de même poids, avec fractionnement explicite des étapes partielles :

| Sous-étape du worker | État | Avancement |
|---|---|---:|
| 1. Crate runtime et politique de durée des leases | Validé | 1,00/1 |
| 2. Lecture transactionnelle de l'outbox et orchestration FIFO | Validé | 1,00/1 |
| 3. Claim exclusif commité avant tout appel réseau | Validé | 1,00/1 |
| 4. Transport, validation des reçus et persistance des outcomes | Partiel : dispatch typé, succès/conflit/rejet permanent persistés sous lease et test SQLite après redémarrage ; adaptateur réseau concret absent | 0,85/1 |
| 5. Reprise après crash et intégration | Partiel : récupération SQLite, jeton paresseux, orchestration one-shot, horloge injectée, test de passage exclusif de l'opération claimée à la factory et tests d'échec de commit des outcomes ; runtime Android/Web et scheduler absents | 0,50/1 |
| **Sous-avancement interne** | **4,35/5** | **87,0 %** |

Les trois premières sous-étapes sont implémentées dans `crates/cultureops-sync-runtime` : politique de durée et création du lease à partir d'un token fourni par la plateforme ; lecture FIFO dans une transaction séparée et commitée avant décision ; claim dans une seconde transaction commitée avant de retourner `Claimed`. Les tests SQLite de stockage couvrent l'exclusivité, les leases durables, la récupération après réouverture et le rejet d'un ancien propriétaire. Le token propriétaire doit toujours venir d'un fournisseur cryptographiquement sûr de la plateforme.

La sous-étape 4 comprend maintenant `SyncTransportPort`, `send_validated_envelope`, `dispatch_claimed_delivery` et `dispatch_claimed_delivery_with_clock`. Le runtime contrôle le scope, l'identité de l'opération, le digest et les capacités serveur avant l'envoi, puis échantillonne l'horloge juste avant le transport. Après le retour réseau, il échantillonne un horodatage frais, vérifie à nouveau le lease, valide le reçu et persiste l'acquittement dans une transaction locale. Le test `clocked_transport_samples_dispatch_time_after_validation_and_before_send` vérifie l'ordre horloge → transport ; le test SQLite `sqlite_dispatch_rejects_a_response_received_after_lease_expiry` vérifie qu'une réponse tardive ne peut pas acquitter l'opération et que celle-ci reste pending. Le test `tests/dispatch_sqlite.rs` utilise un transport simulé et un vrai fichier SQLite pour vérifier le parcours claim → transport → acquittement durable et disparition de la file pending. Le runtime persiste également les conflits et les rejets permanents owner-checked ; le rejet est conservé dans `sync_outbox_rejections` (schéma v9), relu comme `Rejected { code }` après réouverture et exclu des files `pending`/`pending_entries`. Le test de rejet ferme puis rouvre le fichier SQLite et vérifie ces invariants. Le transport réseau effectif (authentification, HTTP/API et décodage strict de la réponse côté adaptateur) reste à fournir par Android/Web ou par un service dédié.

La sous-étape 5 couvre deux chemins de reprise. `recover_ambiguous_claim` recharge les entrées dans une nouvelle transaction et distingue lease actif, lease expiré et état incohérent. `recover_ambiguous_acknowledgement` relit la phase durable dans une transaction fraîche : un acquittement déjà enregistré devient `CompleteLocally`, une opération encore pending devient `ReevaluateQueue`, et une ligne absente, conflictuelle ou rejetée devient `Pause`. Le port de file expose une lecture de phase ; l'adaptateur SQLite l'implémente à partir de la table durable. Le test d'intégration `sqlite_recovery.rs` vérifie la réouverture du fichier SQLite après un acquittement commité et confirme que l'opération ne réapparaît pas dans la file pending. Le workflow **CultureOps Rust Core** a validé formatage, frontières, tests du workspace et Clippy sur le commit `bf06eddfa69d7b77f25ce10abacf5a4251729785`. Le test `one_shot_worker_prepares_only_the_exact_fifo_operation_that_was_claimed` utilise deux entrées FIFO et vérifie que la factory ne reçoit que l'identifiant de la tête revendiquée, après commit des transactions de lecture et de claim. Le test `terminal_outcome_persistence_never_reports_success_when_commit_fails` couvre les chemins Accepted, Conflict et Rejected : si le commit local échoue, chaque API retourne une erreur de persistance au lieu d'annoncer un outcome terminal réussi.

Le 87,0 % interne ne signifie pas que le worker est terminé : il manque un adaptateur réseau concret, la boucle worker/dispatcher, l'intégration dans les runtimes Android/Web et des scénarios de crash plus larges. La synchronisation hors ligne reste officiellement à **3/6 = 50,0 %**, et le global pondéré reste à **48,72 %** jusqu'à validation complète du jalon et des autres blocs.


## Validation du commit c2acc95 — 9 décembre 2026

- Le test SQLite `sqlite_reopen_recognizes_acknowledgement_after_ambiguous_commit_without_redelivery` est présent dans `tests/sqlite_recovery.rs`. Il commit un acquittement, simule la perte de sa confirmation en fermant le store, rouvre la base, appelle `recover_ambiguous_acknowledgement`, vérifie `CompleteLocally`, confirme que la file pending est vide et qu'un nouveau claim retourne `Idle`.
- Workflow **CultureOps Rust Core** : run `48201740042`, réussite.
- Workflow **CI** général : run `48201740194`, réussite. Le job `cultureops-rust`, les tests navigateur storefront/explorateur/écosystème, les tests Supabase et les contrôles firmware présents dans ce run ont terminé avec succès.
- Cette validation confirme le code déjà présent sur `c2acc95b270045f0ddf31555abe7b8e849c8c18d`. Elle ne constitue pas encore un test unique qui traverse `run_one_sync_worker_invocation`, provoque une confirmation de commit perdue après dispatch, puis déclenche automatiquement la récupération. Cette preuve de bout en bout reste ouverte.
- Aucun jalon officiel supplémentaire n'est validé : worker interne **87,0 %**, synchronisation hors ligne **3/6 = 50,0 %**, global pondéré **48,72 %**.


## Validation Rust actualisée — 11 décembre 2026

Référence de code : commit `67aa7235b74e8f8fae595a10797b477defbf2528` sur `cultureops-next/rust-first`, PR #438 toujours ouverte et en brouillon.

- Workflow **CultureOps Rust Core** : run `48870155481`, terminé avec succès. Formatage, frontières entre domaines, tests `cargo test --workspace --all-targets` et Clippy `cargo clippy --workspace --all-targets -- -D warnings` validés.
- Workflow **CI** général : run `48870155588`. Le job `cultureops-rust` a terminé avec succès : `cargo test --workspace`, formatage et Clippy avec avertissements interdits. Les autres jobs de ce workflow étaient encore en cours lors de cette mise à jour ; ne pas présenter la CI générale comme entièrement terminée.
- Les tests SQLite de migration ont été réalignés sur le schéma v12 : fixtures v9/v10 avec outbox existante, préservation d'un payload outbox pendant la migration, remise à l'état v7/v6 en retirant aussi `retry_not_before`, et attente de la version supportée 12.
- Le test de récupération après commit ambigu du worker one-shot reste couvert par `tests/dispatch_sqlite.rs` et `tests/sqlite_recovery.rs`. Le contrat serveur, le transport HTTP concret et les runtimes Android/Web restent hors de cette validation.

Aucun jalon architectural supplémentaire n'est coché par cette passe de correction et de validation. Les poids et dénominateurs restent inchangés : worker de synchronisation suivi en interne **87,0 %**, synchronisation hors ligne officielle **3/6 = 50,0 %**, global pondéré **48,72 %** (affichage **48,7 %**).


## Contrat Sync v1 — proposition soumise à décision, 11 décembre 2026

- Proposition ajoutée : `docs/architecture/sync-wire-contract-proposal-v1.md`, version initiale `7fe6246f8bbccf0d743a941466c31477caa0a967`, précisée par `a0255ad95619b02bf9bd1ef933c4c750391311be`.
- Elle recommande REST HTTPS, GET capacités, POST unitaire, Base64 standard pour les octets canoniques, SHA-256 hex minuscule, mapping HTTP et fixtures de conformité.
- **Statut non approuvé** : aucun DTO normatif, code transport, endpoint, changement Supabase ou déploiement n'a été créé. Les décisions listées dans la section 8 nécessitent validation explicite.
- Le workflow CI général run `48870155588` a maintenant terminé : 13/13 jobs terminés avec succès. Le job Rust, migrations Supabase, tests authentifiés Culture Ops, tests navigateur, firmware, secrets et régressions ont réussi.
- La proposition clarifie le prochain travail mais n'ajoute aucun jalon architectural livré. Progression officielle inchangée : synchronisation hors ligne **3/6 = 50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %**.


## Traçabilité du contrat Sync v1 — 11 décembre 2026

- La proposition wire v1 a été complétée par une matrice de correspondance avec les types Rust réellement présents : `SyncCapabilityDocument`, les limites batch/octet, les codes de conflits, autorisation, erreurs transitoires et rejets.
- Les limites d'octets ne sont pas inventées : leurs valeurs restent à décider. La proposition fixe seulement la règle de cohérence et le mode v1 sans batch.
- Les codes wire sont explicitement reliés aux variantes Core ; toute extension `outcome_unknown` reste une décision séparée, non présentée comme une variante existante.
- Le scope du reçu est reconstruit avec l'identité authentifiée locale ; aucun `user_id` n'est ajouté au DTO.
- Commit de traçabilité : `28d76e1ed53ccedd849ba6f3358f7eb984166966`.
- Aucun code produit, endpoint ou schéma Supabase modifié. Aucun jalon de progression n'est gagné : sync offline **50,0 %**, worker interne **87,0 %**, global **48,72 %**.


## Échec du transport et expiration du claim — 11 décembre 2026

- Inspection de `run_one_sync_worker_invocation`, `dispatch_claimed_delivery_with_clock` et des erreurs `SyncRuntimeDispatchError` dans `crates/cultureops-sync-runtime/src/lib.rs`.
- Comportement observé : une erreur de transport est remontée comme `SyncRuntimeWorkerError::Dispatch`. Le worker ne libère pas le claim et ne programme pas un retry local immédiat. Le lease durable reste donc la barrière de reprise ; le scheduler ne peut reprendre l'opération qu'après l'expiration du lease.
- Interprétation de sûreté : un timeout ou une rupture réseau ne prouve pas que le serveur n'a pas appliqué l'opération. Ne pas convertir automatiquement cette erreur en retry immédiat ni en rejet permanent. Une nouvelle tentative doit conserver la même identité d'opération et le même digest, sous réserve du contrat idempotent serveur encore à approuver.
- Les chemins de commit ambigu de claim, retry et acknowledgement disposent de récupérations distinctes ; le worker traite explicitement les deux derniers cas dans son orchestration. Le transport en échec reste un cas distinct, sans mutation locale terminale.
- Point de couverture restant : ajouter un test worker one-shot avec un transport qui retourne une erreur, vérifier que l'opération n'est ni acquittée ni marquée en rejet et que le claim reste durable jusqu'à son expiration, puis vérifier la reprise après expiration. Le code observé n'est pas modifié dans cette passe ; aucun test n'a été exécuté localement.
- Aucun jalon officiel supplémentaire n'est validé : synchronisation hors ligne **3/6 = 50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %**. La couverture de ce cas est un travail de validation à faire, pas une progression acquise.


## Test worker — erreur de transport et reprise du lease — 11 décembre 2026

- Test d'intégration ajouté dans `crates/cultureops-sync-runtime/tests/dispatch_sqlite.rs` : `sqlite_worker_transport_error_preserves_claim_until_expiry_then_reclaims_same_operation`.
- Le scénario utilise un vrai fichier SQLite et un transport qui retourne une erreur réseau. Il vérifie que le worker remonte l'erreur typée, que l'opération reste Pending, que le compteur de tentative reste à 1, que le lease initial expire à t=190, et qu'une tentative à t=120 attend au lieu de reprendre l'opération.
- À t=190, le test vérifie que la même opération et le même digest redeviennent revendicables avec un nouveau propriétaire. Il couvre ainsi la conservation du claim après une erreur de transport, distinctement de l'annulation d'une future en vol.
- Commit du test : `d88e4ae675c537dae30865a68bd81bc08c5554cb`. Aucun code de production modifié.
- **Validation en attente** : aucun workflow GitHub Actions n'est encore remonté pour ce commit au moment de l'inscription. Ne pas annoncer le test comme exécuté ou réussi avant résultat CI.
- Aucun jalon officiel supplémentaire n'est validé : synchronisation hors ligne **3/6 = 50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %**.


### Correction de formatage — test erreur de transport

- Le premier workflow Rust dédié du test (run `48881114548`, commit `b750fe6de8111aea7dd202074fda1c1648bd3686`) a échoué uniquement à l'étape `cargo fmt --all -- --check` : une ligne vide supplémentaire précédait le nouveau test. Les étapes dépendances, tests et Clippy ont été ignorées après cet échec.
- Correction minimale appliquée au fichier de test, sans changement de logique : commit `5067c525ce59a1e6a7d329676a2672aca8940136`.
- La validation du test lui-même reste en attente d'un nouveau workflow sur ce commit. Aucun résultat de test ou Clippy n'est revendiqué.


### Validation du test worker — erreur de transport — 11 décembre 2026

- Le test d'intégration SQLite `sqlite_worker_transport_error_preserves_claim_until_expiry_then_reclaims_same_operation` est présent dans `crates/cultureops-sync-runtime/tests/dispatch_sqlite.rs`.
- Le scénario vérifie l'erreur transport typée, l'état Pending, l'identité de l'opération, le digest, le compteur et l'horodatage de tentative, ainsi que l'expiration durable du lease à t=190.
- La reprise à t=120 retourne `WaitUntil(190)`; à t=190, le même operation ID est revendicable avec un nouveau propriétaire.
- GitHub Actions **CultureOps Rust Core**, run `48881241845`, commit de tête `bdc312e0c228533c6ca8fcd098f253538a38b60b` : terminé avec succès. Le test est donc exécuté et validé dans le workflow Rust dédié.
- La CI générale run `48881241962` est encore en cours au moment de ce contrôle.
- Aucun code de production n'a été modifié dans cette tranche. Aucun jalon officiel supplémentaire n'est validé : synchronisation hors ligne **3/6 = 50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %**.


### Test de reprise après réouverture SQLite — 11 décembre 2026

- Le test `sqlite_worker_transport_error_preserves_claim_until_expiry_then_reclaims_same_operation` a été renforcé : après l'erreur transport et la vérification de l'état durable, il ferme la connexion SQLite initiale et rouvre le même fichier avant de tester le délai d'attente et la reprise du claim.
- Les assertions à t=120 et t=190 utilisent désormais exclusivement la nouvelle instance `SqliteLocalStore`, ce qui teste la récupération à partir de l'état persistant après fermeture de la connexion.
- Commit du test : `ed58dd15b85eff1851c5658c67d0112f32a3c6b5`.
- GitHub Actions **CultureOps Rust Core**, run `48882020903`, a terminé avec succès sur ce commit : le test renforcé est validé par le workflow Rust dédié.
- La CI générale du commit test (run `48882021030`) et du commit documentaire précédent (run `48882054026`) reste en cours ; aucun échec n'est remonté, mais plusieurs jobs navigateur/E2E/firmware ne sont pas terminés.
- Aucun code de production modifié. Progression officielle inchangée : synchronisation hors ligne **3/6 = 50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %**.


### Perte de confirmation du commit de claim SQLite — 11 décembre 2026

- Le test `one_shot_worker_recovers_ambiguous_sqlite_claim_commit_without_preparing_or_sending` injecte la perte de confirmation du commit durable du claim. Il vérifie l'absence de préparation d'enveloppe et d'appel transport tant que le lease persiste, puis ferme/réouvre SQLite et contrôle la persistance de la même opération, du digest, du compteur et de l'horodatage de tentative et de l'expiration du lease.
- Commit du test : `ca68a282e5971e357dcd30ec9ddf9e0a7ef10e9c`. GitHub Actions **CultureOps Rust Core**, run `48884234445` : succès ; tests workspace, formatage et Clippy réussis sur la toolchain minimale du projet.
- La CI générale de la PR, run `48884234441`, est encore en cours : 12 jobs sur 13 sont terminés avec succès ; le contrôle navigateur `explorer-2d-browser-smoke` reste actif au dernier contrôle.
- Aucun jalon métier supplémentaire n'est validé par ce test de résilience. Progression officielle inchangée : synchronisation hors ligne **3/6 = 50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %**. Aucun endpoint, adaptateur réseau ou changement Supabase n'a été introduit.

- Mise à jour CI générale : le workflow de PR `48884234441` sur le commit `ca68a282e5971e357dcd30ec9ddf9e0a7ef10e9c` est désormais terminé avec **13/13 jobs réussis**, y compris `explorer-2d-browser-smoke` (scène continue, sélection directe, zoom, langues et Academy sur le moteur partagé). Aucun échec.


### Validation CI générale — commit documentaire a04a2aa — 12 décembre 2026

- Le workflow **CultureOps Rust Core**, run `48885036653`, est terminé avec succès.
- La CI générale de la PR, run `48885036640`, est terminée avec **13/13 jobs réussis**. Cela inclut les deux derniers contrôles navigateur `explorer-2d-browser-smoke` et `ecosystem-browser-smoke`, ainsi que les contrôles firmware, Supabase, CultureOps authentifié et régression écosystème.
- La PR #438 reste ouverte, en brouillon et non fusionnée. Tête vérifiée : `a04a2aa0eb31ceb16f425c44c241f1585451c1db`.
- Aucun changement de code métier ou de contrat réseau dans cette tranche. Les pourcentages officiels restent inchangés : global pondéré **48,72 %** ; synchronisation hors ligne **3/6 = 50,0 %** ; worker interne **87,0 %**.


### Récupération d'un accusé de réception au commit ambigu — 12 décembre 2026

- Le worker propage désormais les décisions de récupération au planificateur au lieu de les convertir en erreur de dispatch : une opération durablement **Acknowledged** termine localement avec `RecoveredAcknowledgement`; une opération encore **Pending** retourne `ReevaluateQueue`; une opération **Conflicted**, **Rejected** ou absente retourne `Paused`.
- Le test `worker_recovers_only_durable_acknowledgement_after_commit_error_without_resending` couvre ces branches. Aucun nouvel envoi réseau n'est déclenché par la récupération.
- Correctif de comportement : commit `50dac94416de1baac2e5c67dc428528a3df56142`. Correction rustfmt : commit `a8c6f61980269f0a90c03f1d9d57737d9bcf1125`.
- GitHub Actions **CultureOps Rust Core**, run `48898109432`, sur `a8c6f61` : succès complet. Tests du workspace, formatage et Clippy réussis.
- CI générale de la PR, run `48898109432` : **13/13 jobs réussis**, dont firmware, navigateur, CultureOps authentifié, Supabase et tests de régression.
- PR #438 vérifiée ouverte, en brouillon et non fusionnée. Aucun endpoint, contrat réseau ou changement Supabase introduit.
- Les jalons officiels restent inchangés : global pondéré **48,72 %**, synchronisation hors ligne **3/6 = 50,0 %**, worker interne **87,0 %**.


## Validation de la récupération d'accusé — phase Rejected — 12 décembre 2026

- Le test `worker_recovers_only_durable_acknowledgement_after_commit_error_without_resending` couvre désormais explicitement la phase `Rejected { code: InvalidEnvelope }`, en plus des phases Acknowledged, Pending, Conflicted et de l'absence de ligne.
- Pour une phase Rejected durable, la récupération retourne `SyncRuntimeWorkerOutcome::Paused` ; aucun nouvel envoi réseau n'est effectué.
- Commit du test : `15647b117b129692ed11a40c61beb5938ed4d2c0`.
- GitHub Actions CI générale, run `48899883604` : 13/13 jobs terminés avec succès. Le job `cultureops-rust` a validé les tests du workspace, `cargo fmt --check` et Clippy avec avertissements interdits.
- Cette couverture supplémentaire ne valide ni le transport serveur ni le contrat wire proposé. Aucun jalon officiel supplémentaire n'est coché : synchronisation hors ligne **3/6 = 50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %** (affichage **48,7 %**). La PR #438 reste ouverte, en brouillon et non fusionnée.


### Commit ambigu du snapshot de récupération d'accusé — 12 décembre 2026

- Nouveau test `acknowledgement_recovery_does_not_accept_a_phase_when_fresh_read_commit_fails` : même si la lecture fraîche retourne en mémoire une phase `Acknowledged`, le runtime ne l'accepte pas lorsque le commit de la transaction de lecture échoue. Il retourne l'erreur `CommitAcknowledgementRecoveryRead` et ne valide aucun commit.
- Commit : `81038e59cb06cbcd7276628afef4cdefab003284`.
- GitHub Actions **CultureOps Rust Core**, run `48901182570` : succès. CI générale de PR, run `48901182745` : **13/13 jobs réussis**, dont `explorer-2d-browser-smoke`.
- PR #438 vérifiée ouverte, en brouillon et non fusionnée ; tête `81038e59cb06cbcd7276628afef4cdefab003284`.
- Aucun endpoint, transport concret, changement Supabase ou contrat wire approuvé. Jalons officiels inchangés : synchronisation hors ligne **3/6 = 50,0 %**, worker interne **87,0 %**, global pondéré **48,72 %** (affichage **48,7 %**).


## Validation du jalon Laboratory 9 — équipements et opérations — 12 décembre 2026

- Le domaine `equipment.rs` fournit les identifiants et types d'équipement, le catalogue validé, les événements append-only, l'historique chronologique, les échéances de calibration/maintenance et leur suivi.
- `EquipmentRegister::operational_reports` produit un instantané par équipement avec dernière activité, dernier service et échéances encore ouvertes à la date demandée ; les événements postérieurs à l'instantané sont exclus.
- Les tests d'intégration `equipment_operations.rs` couvrent le catalogue, l'historique, les appendions, les échéances, les rapports consolidés et les lectures historiques.
- Commit de code validé : `73eb89977844df2a754708ba444d512d56b01282`. GitHub Actions **CultureOps Rust Core**, run `48917062966`, et **CI** générale, run `48917062988`, terminés avec succès.
- Le jalon Laboratory 9 est donc validé : **9/10 = 90,0 %**. Le jalon 10 reste ouvert : retrait des façades et règles métier transitoires de Core.
- Global recalculé à poids constants : **51,52 %** (affichage **51,5 %**). PR #438 reste ouverte, en brouillon et non fusionnée.


## Validation du jalon Green Tech 3 — sites, capteurs et télémétrie — 14 décembre 2026

- `EnvironmentalSite` et `EnvironmentalSiteRegister` portent les sites géoréférencés, les bornes géographiques, l'altitude facultative et l'unicité des identifiants.
- `EnvironmentalSensor` et `EnvironmentalSensorRegister` imposent le rattachement à un site connu, des paramètres uniques et non vides, ainsi qu'une chronologie d'installation/retrait cohérente.
- `EnvironmentalTelemetry` et `EnvironmentalTelemetryRegister` ajoutent les relevés physiques : valeur finie, unité, paramètre déclaré par le capteur, référence à un capteur existant, horodatage compris dans son cycle de vie et identifiant de relevé unique.
- Tests couvrant les coordonnées invalides, sites/capteurs inconnus, doublons, paramètres non déclarés, valeurs/unités invalides et relevés après retrait.
- Commit validé : `61ea3850b0521dc1bc6c87ced72db5f1bdc56c08`. Workflow **CultureOps Rust Core** run `49335170866` : succès (formatage, tests du workspace et Clippy).
- Le jalon Green Tech 3 est validé : **3/7 = 42,9 %**. Les connecteurs de données externes, la persistance et le traitement satellite restent ouverts.
- Global recalculé à poids constants : **52,81 %** (affichage **52,8 %**). PR #438 reste ouverte, en brouillon et non fusionnée.


## Validation du jalon Green Tech 4 — NASA POWER Daily Point — 15 décembre 2026

- Le connecteur NASA POWER Daily Point est intégré au port applicatif Green Tech. Le transport natif `UreqNasaPowerHttpTransport` est concret et couvert par des tests HTTP locaux (réponse réussie et rejet des statuts non-success) ; la construction de requête, le décodage des séries, les unités, les dates, les valeurs invalides et les valeurs `-999` sont testés.
- Le test d'intégration `nasa_power_provider_ingests_and_persists_real_decoded_daily_series` dans `crates/cultureops-storage-sqlite/src/environmental_observation_store.rs` traverse le transport simulé, le client NASA POWER, le provider Green Tech, `ingest_and_persist_environmental_context`, la transaction SQLite et la relecture du registre persistant. Il vérifie trois observations et la conservation du marqueur `NoData` pour la valeur fournisseur `-999`.
- Commit validé : `758e7637b927ce28fc02b1fe175949115f625645`. GitHub Actions **CultureOps Rust Core**, run `49652384206` : succès complet (formatage, frontières, tests workspace, Clippy). Dans la CI générale run `49652384186`, le job `cultureops-rust` a également réussi ; la CI générale complète restait en cours et le job d'audit Batch Tracker était en échec indépendant. Aucune réussite globale de CI n'est revendiquée ici.
- Le jalon Green Tech 4/7 est coché parce que l'adaptateur concret et la persistance intégrée sont présents et validés ; cela ne valide pas les jalons Sentinel-2/MODIS, le cache multi-adaptateurs ou OSINT. Le sous-système distinct « Données satellitaires et environnementales historiques » est recalculé séparément : son jalon 1 (lecture historique NASA POWER) est validé sur la même preuve d'ingestion persistée, soit 1/5 ; les jalons d'import planifié et de télédétection raster restent ouverts.
- Recalcul correctif du 22 décembre 2026, après vérification de la branche : le jalon 1/5 « lecture historique NASA POWER » est également validé, car le test d'intégration prouve l'ingestion, la persistance SQLite et la relecture. Les jalons 2 à 5 restent ouverts. Données satellitaires et environnementales historiques : **1/5 = 20,0 %**, contribution **1,20/6**. Green Tech reste **4/7 = 57,1 %**, contribution **5,14/9**. Global recalculé à poids constants : **55,29 %** (55,292857 % non arrondi). Aucun schéma ou donnée Supabase modifié ; aucune fusion ni aucun déploiement.


## Sentinel Hub Process API — requête NDVI bornée — 22 décembre 2026

- Ajout de `build_sentinelhub_ndvi_process_body` dans `crates/cultureops-application-adapters/src/sentinelhub_process.rs`, exporté par le crate adapters.
- Le builder construit une requête Copernicus Data Space Sentinel Hub Process API pour Sentinel-2 L2A : emprise CRS84 explicite, intervalle UTC, filtre de couverture nuageuse, sélection `leastCC`, dimensions de sortie bornées à 2500 × 2500 et NDVI calculé en `FLOAT32` dans un GeoTIFF.
- Validation des bornes géographiques, dates UTC (calendrier grégorien, années bissextiles et heures), dimensions et couverture nuageuse. Tests ajoutés pour le contrat JSON et les cas invalides.
- Limites actuelles : il s'agit d'un constructeur de requête pur, pas encore d'un client HTTP/OAuth ; aucun secret Copernicus n'est requis ni stocké. La réponse GeoTIFF n'est pas encore téléchargée, décodée, contrôlée (CRS/transform/NoData), ni raccordée à la persistance. Le filtre `maxCloudCoverage` est un filtre de scène, pas un masque nuage pixel par pixel. La sélection `leastCC` peut produire un résultat mosaïqué sur la période, elle ne garantit pas une scène STAC unique.
- Commits : builder `c638e983cf3d7fdf0773de8b538397a6ca1efb94`, validation calendrier `3c21871ea83695553806b3299820c43442f55d36`, export `3bacaa112613ec6a639592a7fd4e85877f1fe5c3`.
- Cette tranche prépare une voie de traitement AOI, mais ne valide aucun jalon Green Tech ni aucune donnée satellite historique. Les pourcentages officiels restent inchangés : Green Tech **4/7 = 57,14 %** ; données historiques **1/5 = 20,00 %** ; global pondéré **55,29 %**. Tests ajoutés mais non exécutés localement ; CI à vérifier sur la tête courante.

## Décodeur Sentinel-2 JP2 — 22 décembre 2026

- Ajout de `Sentinel2Jp2RasterDecoder` dans `crates/cultureops-application-adapters/src/sentinel2_jp2_decoder.rs`, adossé à `dicom-toolkit-jpeg2000 0.5.0`.
- Le chemin décode les conteneurs JP2/codestreams en conservant les échantillons natifs 16 bits, refuse les bandes autres que B04/B08, vérifie le budget de pixels avant décodage, exige les métadonnées de projection STAC, contrôle dimensions/CRS/transformation affine et applique NoData + scale/offset du Raster Extension.
- Trois tests sont ajoutés : décodage JP2 et calibration, refus avant décodage au-delà du budget, refus en l'absence de géoréférencement. Ils utilisent un fixture JP2 synthétique lossless produit avec l'encodeur de la même bibliothèque.
- Limite assumée : la bibliothèque décode une image complète. Ce nouvel adaptateur est donc borné par un plafond de pixels et n'est pas branché au contrat de fenêtres streaming. Les scènes Sentinel-2 10 m complètes dépassent le budget par défaut ; leur décodage intégral reste ouvert. Aucun succès de pipeline sur une scène Copernicus réelle n'est revendiqué.
- Dépendance pure Rust sous licence MIT/Apache ; son MSRV est Rust 1.80. Le workspace passe donc de `rust-version = "1.77"` à `1.80`. La CI est configurée pour exécuter le workspace sur le MSRV 1.80, Rust 1.88 et la toolchain stable.
- Commit de code principal : `af87de835584557d97fccf26249bdfb8b780d445`. Commits de dépendance, MSRV, CI et export : `cb79606e986d44ba8f57a467ed52004ed84a8da7`, `b6cfca27f2293c0f6f43c4144f98542936c6e033`, `c9dd88c48942853aefb07445039ecf886061c9f1`, `cca0d710757f0a6d99804ac62614efca932b8485`. Correction des assertions flottantes : `e1e8977328c17142bbcee3a3c961693b2255fb18`. Configuration CI stable/MSRV : `1a88487d26f19a42419267b3234d398b48c730fa`.
- Au dernier contrôle, aucun workflow GitHub Actions ni statut de commit n'était remonté pour la tête PR. Le code et les tests sont présents mais non exécutés/validés par CI. Aucun jalon officiel n'est coché sur cette seule base : Green Tech reste **4/7 = 57,14 %**, données historiques **1/5 = 20,0 %**, global pondéré **55,29 %**.

- Complément de test : le fixture JP2 place maintenant un échantillon NoData à zéro et vérifie qu'il reste absent après décodage, puis vérifie la calibration d'un échantillon valide. Commit : `2b42df077d2590569885a00b18a1f8212585b605`. Aucun workflow ni statut CI n'est encore remonté pour cette tête.

- Matrice CI élargie à `1.80.0`, `1.88.0` et `stable` : commit `f2bd35ec04b023f2dbd76225fa6bfa041017a797`. Les exécutions correspondantes restent à confirmer.


## Correction JP2 — calibration obligatoire (22 décembre 2026)

- Un contrôle complémentaire a identifié un risque scientifique : si les métadonnées STAC `raster:bands` étaient absentes, le décodeur JP2 renvoyait auparavant les DN bruts comme s'il s'agissait de réflectance physique.
- Test de régression ajouté en premier : `rejects_jp2_without_raster_band_calibration_metadata`.
- Correctif : le décodeur refuse désormais un asset JP2 sans métadonnées de calibration de bande. La calibration NoData/scale/offset n'a plus de chemin de contournement silencieux.
- Commits : test `c8af386f59e361a8aefa39bc7c7b04b651862bea`, correctif `aaec23df56c617c67f429314299611b66572f69f`.
- Validation : code et test présents sur la branche. Aucun run GitHub Actions n'est disponible pour ces commits à ce stade ; résultat d'exécution non revendiqué.
- Les ratios officiels restent inchangés : Green Tech **4/7 = 57,14 %** ; données satellitaires historiques **1/5 = 20,00 %** ; global pondéré **55,29 %**.


## Sentinel Hub — transport OAuth2 et téléchargement GeoTIFF — 22 décembre 2026

- Ajout de `SentinelHubCredentials` et `SentinelHubNativeClient` dans `crates/cultureops-application-adapters/src/sentinelhub_transport.rs` (cible native uniquement).
- Le client utilise le flux OAuth2 `client_credentials` CDSE, encode correctement les identifiants en formulaire URL-encoded et garde le jeton en cache en mémoire jusqu'à 30 secondes avant son expiration. Les secrets et jetons ne sont pas exposés par les types Debug ni dans les erreurs typées.
- Le client poste la requête NDVI au Process API et télécharge la réponse avec une limite de 64 Mio. Il rejette les réponses vides ou ne présentant pas une signature TIFF classique/BigTIFF.
- Tests ajoutés pour l'encodage des identifiants spéciaux, le rejet des identifiants vides et les signatures TIFF. Ils sont présents dans le dépôt mais ne sont pas déclarés exécutés : aucun résultat de CI n'a encore été constaté au moment de cette mise à jour.
- Limites restantes : pas de test d'intégration avec un compte Copernicus réel ; le GeoTIFF est seulement téléchargé et son en-tête vérifié, pas encore décodé ni contrôlé pour CRS, transformation affine, NoData ou dimensions effectives ; aucune persistance ni provenance de scène ajoutée. Le cache est en mémoire du client, pas partagé entre processus.
- Commits : test initial `7eafb4ec4d813a8314cfae18132788323a6d0ba2`, transport `23e5346492b4931088571b569526c05a522e5c6f`, contrôle TIFF `9de60548b21c831cb236a8da740abdb043858670`, export `867d9c69281d28f3a6754084d15a2c56df901d8c`, correction des fixtures `934a170a70f6b716904bbad7eeba79fb9a0de0ba`.
- Aucun jalon Green Tech n'est encore coché sur cette seule base : le transport est présent, mais le chemin complet de traitement et de persistance n'est pas validé. Pourcentages inchangés : Green Tech **4/7 = 57,14 %** ; données satellitaires et environnementales historiques **1/5 = 20,00 %** ; global pondéré **55,29 %**.


## Sentinel Hub — validation du GeoTIFF NDVI — 22 décembre 2026

- Nouveau module natif `sentinelhub_geotiff.rs` : ouverture du GeoTIFF reçu avec le lecteur GeoTIFF déjà présent dans le workspace.
- Validation stricte : raster non vide, une seule bande, 32 bits IEEE float (SampleFormat=3), code EPSG présent, transformation affine finie et non singulière, NoData numérique si le tag existe.
- Le client OAuth/Process API appelle désormais cette validation avant de retourner le résultat. La réponse expose les octets et les métadonnées spatiales validées (largeur, hauteur, CRS, affine, NoData).
- Tests ajoutés : fixture GeoTIFF FLOAT32 géoréférencée et rejet d'une réponse JSON non-TIFF. Tests non exécutés localement et aucun statut CI constaté pour ces commits.
- Limite : les valeurs pixel FLOAT32 ne sont pas encore lues ni contrôlées (plage NDVI, NaN/NoData, infinis) ; la persistance et la provenance d'acquisition restent à raccorder.
- Commits : test de validation `864562817da7e68c34d84058daeeaf2f6232019f`, intégration client `258e6de182c60bda04d5d7590af486b4519545f0`, export `529cb8edb3c0fb533149b41b2a5ada55505595c9`.
- Progression officielle inchangée tant que la lecture des pixels et la persistance ne sont pas démontrées : Green Tech **4/7 = 57,14 %** ; historique satellitaire/environnemental **1/5 = 20,00 %** ; global pondéré **55,29 %**.


## Sentinel Hub — lecture bornée des pixels NDVI — 22 décembre 2026

- Ajout de `read_sentinelhub_ndvi_window` : lecture d'une fenêtre FLOAT32 à la demande, sans matérialiser le raster entier en mémoire.
- Les NaN et la valeur NoData déclarée sont convertis en pixels absents ; les infinis et valeurs finies hors intervalle physique [-1, 1] sont rejetés. Les coordonnées et dimensions de fenêtre sont contrôlées avant lecture.
- Tests ajoutés : lecture d'une fenêtre 2×2 dans un raster géoréférencé 4×4, conversion NaN, rejet de fenêtre hors limites et rejet d'une valeur NDVI hors plage.
- Le code utilise la même bibliothèque GeoTIFF déjà employée pour Sentinel-2. Les tests ne sont pas encore exécutés : aucun outil Cargo local et aucun résultat de workflow CI associé aux commits n'est disponible.
- Le client de téléchargement expose toujours les octets et les métadonnées validées ; la lecture fenêtrée est exportée séparément afin de permettre un futur calcul/stockage incrémental sans décoder toute l'image.
- Limites : pas encore d'agrégation/statistiques NDVI, de persistance raster/tuile ni d'enregistrement de provenance du traitement. La validation d'une fenêtre n'est pas une preuve d'intégration complète du pipeline.
- Commits : test de lecture `8c7830d419386a4bf20864df45b85d522bfaa0a6`, export `8fd62c893afddac0259f76f3fbb32b528fc83a80`, suppression du fichier temporaire `6fb8418d25d14ff39266f57b47eebfa0c7a245c1`.
- Pourcentages officiels inchangés : Green Tech **4/7 = 57,14 %** ; données historiques **1/5 = 20,00 %** ; global pondéré **55,29 %**.


## Sentinel Hub — agrégation NDVI en fenêtres bornées — 22 décembre 2026

- Ajout de `summarize_sentinelhub_ndvi_geotiff` et `SentinelHubNdviStatistics` : calcul incrémental du nombre de pixels valides/NoData, minimum, maximum et moyenne, en parcourant des fenêtres dont le nombre d'échantillons ne dépasse pas le budget fourni.
- Les métadonnées géospatiales validées (dimensions, CRS, affine, NoData) sont conservées dans le résultat. Un budget de fenêtre nul est refusé ; les contrôles de pixels existants continuent de rejeter les valeurs infinies et NDVI hors [-1, 1].
- Tests ajoutés pour une image 3×2 répartie sur plusieurs fenêtres, avec deux NoData et quatre valeurs valides, et pour le rejet d'un budget nul.
- Limite technique à traiter ensuite : le chemin actuel réouvre et revalide le GeoTIFF à chaque fenêtre. La mémoire décodée reste bornée, mais le coût CPU/I/O est inutilement élevé ; prochaine amélioration : garder un lecteur ouvert pendant toute l'agrégation. Pas de persistance ni de provenance d'acquisition/traitement.
- Commits : agrégateur et tests `85bafd286a9077831ba91ac44b15d11ee0dd0a44`, export public `10bd0f2fc1904b25f8e3e6e7b31b29c3cd342127`.
- Tests non exécutés localement ; aucun résultat CI n'est présumé. Aucun jalon officiel Green Tech n'est validé par cette seule tranche : **4/7 = 57,14 %** ; données historiques **1/5 = 20,00 %** ; global pondéré **55,29 %**.


## Sentinel Hub — réutilisation du lecteur pendant l'agrégation — 22 décembre 2026

- Optimisation du parcours NDVI : l'agrégateur ouvre désormais le GeoTIFF une seule fois, valide ses métadonnées une fois, puis réutilise le même lecteur pour chaque fenêtre bornée. La fonction publique de lecture d'une fenêtre conserve son comportement et passe elle aussi par les fonctions internes partagées.
- Correction de cohérence API : l'erreur de dépassement des compteurs et les types/fonctions de statistiques sont maintenant déclarés et exportés depuis le crate d'adaptateurs.
- La couverture de test existante de l'agrégateur vérifie les statistiques sur plusieurs fenêtres et le comptage NoData ; elle n'a pas été exécutée dans cet environnement. Il reste nécessaire de lancer Cargo et la CI pour confirmer compilation et tests.
- Commits : réutilisation du lecteur `5f3c7aa605aa06ce43741eebd2da727bde56d2cb`, déclaration de l'erreur `0a97b559ad245445f09d5cb5528bdbcb59897412`, export public `f35a93602b283f31fe7e14f430b07df531b0037c`.
- Aucun jalon métier supplémentaire n'est validé : Green Tech **4/7 = 57,14 %** ; historique satellitaire **1/5 = 20,00 %** ; global pondéré **55,29 %**.
