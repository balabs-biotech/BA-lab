# Registre de récupération — application actuelle

Dernière vérification : branche `main`, commit `27e697f6a5c15683ebce6b93e906403ac78455d8`.

Ce registre est volontairement conservateur. « À extraire » signifie que le comportement doit être caractérisé et testé avant d'être recopié. « À analyser » n'est pas un feu vert pour dépendre directement du fichier.

## 1. Éléments identifiés

| Élément | Emplacement actuel | Première décision | Critère de reprise |
|---|---|---|---|
| Authentification et sessions | `batch-tracker/tracker.js` | Extraire les cas d'utilisation | Tests connexion, déconnexion, session expirée, changement d'organisation |
| Contexte organisationnel | `batch-tracker/tracker.js` | Extraire | Aucune confiance dans les IDs fournis par l'interface |
| Accès Supabase et lectures | `batch-tracker/tracker.js` | Réécrire dans l'adaptateur | Contrats et filtres alignés avec le schéma et RLS |
| Cultures | `batch-tracker/tracker.js` | Extraire / adapter | Catalogue, détails, création, mise à jour et domaines |
| Lots et étapes | `batch-tracker/tracker.js` | Extraire / adapter | Cycle de vie, transitions, lieux, QC |
| Observations | `batch-tracker/tracker.js` | Extraire / adapter | Validation, création, historique et contexte |
| Mesures | `batch-tracker/tracker.js` | Extraire / adapter | Variable, unité, cible, valeurs, historique |
| Protocoles / expériences / unités | `batch-tracker/tracker.js` | À cartographier | Schéma et transitions métier confirmés |
| BAL-JSON | `batch-tracker/bal-json-import.js`, schémas et Edge Function | Réutiliser le contrat serveur ; refaire l'interface | Preview, validation, confirmation, idempotence, résultat incertain |
| Filiation biologique | `batch-tracker/mycology-lineage-visuals.js` | Récupérer l'algorithme après découplage DOM | La donnée d'entrée est un modèle typé, pas un bouton HTML |
| Journal d'activité | `batch-tracker/mycology-activity-timeline.js` | Récupérer le modèle de présentation si utile | Timeline alimentée par données, sans lecture du DOM |
| Visualisation laboratoire | `batch-tracker/laboratory-process-visuals.js` | Réutiliser après extraction | Les étapes proviennent du modèle métier, pas des statuts rendus |
| Scènes sectorielles | `batch-tracker/cultureops-pixi-scenes.js`, `workspace-visuals.js` | Sélectionner uniquement ce qui est utile | Pas de scène bloquante, fallback statique et coût GPU maîtrisé |
| Navigation horizontale et pages | `workspace-pages.js`, `workspace-entry.js` | Ne pas reprendre l'implémentation | Nouveau modèle de navigation explicite |
| HTML et CSS historiques | `workspace.html`, `tracker.css`, styles de workspace | Ne pas réutiliser comme base | Nouveau système de composants et cascade propre |

## 2. Fichiers prioritaires pour l'audit détaillé

- `batch-tracker/tracker.js` — fichier de 277 856 octets au commit de référence ; contient des accès Supabase, de l'état et du DOM. Il ne doit pas devenir la nouvelle couche de service.
- `batch-tracker/bal-json-import.js` — contrat d'import côté interface à comparer à l'Edge Function.
- `batch-tracker/mycology-lineage-visuals.js` — visualisation qui collecte actuellement des nœuds dans le DOM.
- `batch-tracker/mycology-activity-timeline.js` — visualisation/chronologie à découpler.
- `batch-tracker/laboratory-process-visuals.js` — vue de processus à alimenter par modèle de données.
- `schemas/` et `supabase/` — schémas versionnés, migrations, fonctions et tests à corréler.

## 3. Ce qui ne doit pas être copié

- Le HTML partagé de l'ancien espace de travail.
- Les sélecteurs DOM ou les références globales du gros fichier `tracker.js`.
- Les couches CSS accumulées et règles de surcharge de l'interface actuelle.
- Le système qui déplace des éléments DOM existants pour simuler une navigation.
- Une logique serveur déjà implémentée dans une Edge Function ou une RPC : ne pas en créer une deuxième copie côté client.

## 4. Registre fonctionnel à compléter

La cartographie exacte doit recenser, pour chaque opération :

| Champ obligatoire | Description |
|---|---|
| Cas d'utilisation | Nom métier observable |
| Entrées | Champs, types, limites et valeurs optionnelles |
| Préconditions | Authentification, rôle, contexte et état courant |
| Règles | Validation et transitions confirmées |
| Lectures/écritures | Tables, RPC ou Edge Functions sollicitées |
| Erreurs | Cas d'échec et comportement attendu |
| Effets secondaires | Historique, synchronisation, notifications |
| Tests existants | Fichier et scénario de référence |
| Nouvelle cible | Service, port, adaptateur, tests |
| Statut | À analyser / caractérisé / extrait / intégré / supprimé |

Aucun cas d'utilisation ne sera marqué « migré » sans cette traçabilité et un test de parité.
