# CLAUDE.md

Les règles techniques du projet (architecture, commandes, validation, revue de
code) sont dans `AGENTS.md` et s'appliquent intégralement :

@AGENTS.md

## Contexte du fork

- Ce dépôt est un **fork personnel** de Wealthfolio : `RubanTome/wealthfolio`
  (remote `origin`).
- Le projet original (`afadil/wealthfolio`) est l'upstream. **Ne jamais ouvrir
  de pull request, d'issue ni pousser quoi que ce soit vers le dépôt original.**
- Objectif : adapter Wealthfolio à mon usage en ajoutant, retirant et modifiant
  certaines fonctionnalités. La liste sera précisée au fil des demandes (voir «
  Fonctionnalités prévues » ci-dessous).

## Workflow Git

- `main` est la branche d'intégration : c'est là que tout est fusionné et qu'on
  retrouve la version complète dont j'ai besoin.
- **Ne jamais développer directement sur `main`.** Pour chaque fonctionnalité
  demandée, créer une branche dédiée depuis un `main` à jour. Seule exception :
  le fichier `CLAUDE.md` lui-même peut être commité sur `main`.
- **Une branche par fonctionnalité**, avec un nom court qui décrit la
  fonctionnalité (ex. ajout d'un graphe → branche `graphe`).
- Quand la fonctionnalité est prête et validée par moi, elle est fusionnée dans
  `main` (via une PR sur mon fork).
- Messages de commit au format Conventional Commits, comme l'historique existant
  (`feat(scope): ...`, `fix(scope): ...`).
- Les pull requests ciblent **uniquement `main` de mon fork**. Toujours préciser
  le dépôt et la base explicitement, car `gh` peut proposer l'upstream par
  défaut sur un fork :

  ```sh
  gh pr create --repo RubanTome/wealthfolio --base main --head <branche>
  ```

- Vérifier avant chaque `gh pr create` / `gh pr ...` que la cible est bien
  `RubanTome/wealthfolio`. En cas de doute, demander.
- Ne pas fusionner (merge) les PR moi-même sans accord explicite.

## Équipe d'agents

- La session principale est le **chef de projet**. Au début de chaque session,
  il lit `.claude/team/memoire/chef.md` (état, décisions, prochaine étape) ; il
  lit `.claude/equipe.md` (déroulé, règles d'économie de tokens) seulement quand
  il lance ou encadre l'équipe.
- La racine du dépôt reste **toujours** sur la branche `equipe-agents` : on n'y
  change jamais de branche. Chaque fonctionnalité vit dans `wt/<branche>/`.
- Les sous-agents (`.claude/agents/`) n'ont besoin d'aucun de ces deux fichiers
  : leur fiche, leur mémoire et le contrat suffisent.
