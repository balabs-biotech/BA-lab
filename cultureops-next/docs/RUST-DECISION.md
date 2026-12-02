# Décision technique — Rust et WebAssembly

Statut : décision initiale.  
Décision actuelle : **ne pas ajouter Rust au socle de démarrage**.

## Pourquoi

La première charge de CultureOps est une application d'interface et d'orchestration de données via Supabase. La plupart des opérations — formulaires, navigation, CRUD, contrôles de saisie, appels réseau, gestion de session — ne deviennent pas plus robustes en étant réécrites en Rust.

Un module Rust introduit une deuxième chaîne de compilation, des problèmes de compatibilité WASM, une surface de test supplémentaire et un coût de maintenance. Il doit donc résoudre un problème mesuré.

## Cas où Rust sera évalué

- simulations biologiques ou modèles dynamiques avec beaucoup d'itérations ;
- calculs scientifiques lourds ou traitement de grandes séries temporelles ;
- algorithmes de graphe dont le temps d'exécution devient mesurablement problématique ;
- traitement de fichiers volumineux côté client, sans transfert inutile ;
- moteur local/offline nécessitant des performances et des garanties de mémoire prévisibles.

## Cas où TypeScript restera le bon choix

- navigation, interactions et composants ;
- accès Supabase, RPC et Edge Functions ;
- validation de formulaires et orchestration ;
- affichage de tableaux, fiches et historiques usuels ;
- synchronisation réseau et gestion de session ;
- règles simples de domaine qui ne sont pas intensives en calcul.

## Critères d'adoption

Un module Rust ne peut être accepté que si :

1. le coût est mesuré sur des données réalistes ;
2. un prototype TypeScript de référence existe ;
3. le benchmark démontre un gain matériel sur les appareils ciblés ;
4. le contrat WASM est petit, stable et versionné ;
5. les erreurs, limites d'entrée et versions de données sont testées ;
6. une implémentation ou un fallback TypeScript reste disponible si la charge le justifie ;
7. la maintenance Rust/WASM est documentée.

## Emplacement éventuel

```text
cultureops-next/
  rust/
    <module-calcul-isole>/
  src/
    infrastructure/
      wasm/
```

Le module Rust ne doit jamais accéder directement à Supabase, au DOM ou au stockage de session. Il reçoit des données typées, calcule, puis retourne un résultat vérifiable.

## Bundler

Vite 8 intègre Rolldown, un bundler réécrit en Rust. C'est une propriété interne de l'outil de build, pas une raison pour introduire du Rust dans le code métier.
