# Contrat de données — catalogue des cultures

Vérifié en lecture seule sur le projet Supabase existant le 2 décembre 2026. Ce document décrit les colonnes réellement présentes ; il ne crée ni ne modifie de schéma.

## Relations confirmées

### `public.cultures`

- `organization_id` (uuid, obligatoire)
- `id` (uuid, obligatoire)
- `code` (text, obligatoire)
- `culture_type` (text, obligatoire, référence `culture_types.code`)
- `material_id` (uuid, obligatoire)
- `parent_culture_id` (uuid, nullable)
- `experiment_id`, `experimental_unit_id`, `protocol_version_id`, `environment_id` (uuid, nullable)
- `started_at` (timestamptz, nullable)
- `metadata` (jsonb, obligatoire)
- `created_at` (timestamptz, obligatoire)
- champs de synchronisation Notion et profil de souche biologique

La table `cultures` ne possède pas de colonne `name` ni de colonne `status`. Il ne faut donc pas inventer ces propriétés dans l'adaptateur.

### `public.materials`

- `organization_id`, `id`, `material_code`, `material_type` (obligatoires)
- `strain_id`, `parent_material_id` (nullable)
- `state` (enum obligatoire)
- `generation` (integer nullable)
- `metadata` (jsonb obligatoire)
- `created_at` (timestamptz obligatoire)

Valeurs vérifiées de `material_state` : `active`, `archived`, `depleted`, `discarded`.

L'état affiché dans le catalogue est donc celui du matériel lié, pas un état propre à la culture.

### `public.culture_types`

Catalogue de référence global : `code`, `label`, `parent_code`. Il sert à traduire `cultures.culture_type` en libellé.

## Sécurité vérifiée

Les politiques SELECT sur `cultures` et `materials` s'appliquent au rôle `authenticated` et appellent `private.is_org_member(organization_id)`.

Les politiques INSERT/UPDATE/DELETE de ces tables exigent `private.is_org_writer(organization_id)`.

Conséquences pour le futur adaptateur :
- ne jamais interroger le catalogue avec un client privilégié côté navigateur ;
- conserver la session utilisateur et laisser RLS appliquer l'appartenance ;
- le contexte d'organisation sert à l'interface, mais ne remplace jamais RLS ;
- le premier adaptateur sera strictement en lecture seule ;
- ne pas charger de culture sans résoudre son matériel lié et son type de culture ;
- si une relation manque ou est inaccessible, présenter une erreur explicite plutôt que fabriquer une valeur.

## Modèle de présentation du catalogue

```js
{
  id,
  code,
  cultureTypeCode,
  cultureTypeLabel,
  materialCode,
  materialState,
  generation,
  createdAt
}
```

Ce modèle est une projection de présentation, pas une nouvelle table ni un remplacement des enregistrements Supabase.

## Limite actuelle

L'interface de démonstration utilise des données fictives et n'appelle pas Supabase. La connexion réelle attend encore la cartographie du bootstrap d'authentification et de la sélection d'organisation existants.
