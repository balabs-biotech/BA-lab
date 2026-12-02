# Politique d'adoption de Rust

## Principe

Rust est un outil ciblé, pas une obligation architecturale. La priorité est la fiabilité et la réparabilité du produit, pas le nombre de langages employés.

## Rust est retenu si au moins un besoin est démontré

- calcul scientifique intensif ou simulation ;
- traitement local de gros volumes de mesures ;
- algorithme de graphe ou de lignées dont le coût est significatif ;
- parsing/validation très volumineux où le profilage révèle un goulot d'étranglement ;
- traitement offline exigeant des performances et une sûreté mémoire fortes.

## Architecture d'intégration possible

- Rust compilé en WebAssembly pour un calcul exécuté dans le navigateur ;
- service Rust séparé si le traitement doit être côté serveur ;
- API TypeScript stable entre l'interface et le moteur Rust.

Le choix WASM vs service est fait au cas par cas, selon volume, latence, environnement d'exécution et coût d'exploitation.

## Conditions obligatoires avant adoption

1. Benchmark d'une implémentation TypeScript de référence.
2. Profilage reproductible qui démontre le besoin.
3. Tests de parité sur des jeux de données déterministes.
4. Contrat d'entrée/sortie versionné.
5. Gestion des erreurs, annulation et limites de ressources.
6. Documentation de compilation, distribution et mise à jour.
7. Vérification que le coût de maintenance supplémentaire est inférieur au gain obtenu.

## Ce qui reste en TypeScript

Navigation, formulaires, authentification côté client, orchestration Supabase, validations simples, gestion d'état et logique métier non intensive.

Aucun module Rust n'est introduit avant qu'un cas réel ne remplisse ces critères.
