# QUIRE v0.4 — Triagem

**Status:** backlog aprovado em 2026-12-10; lote 1 em execução · 0 de 5 fases completas · branch `feat/v0-4` · 0/28 tarefas
**Spec:** `spec.md` · **Design:** `design.md` · **Tarefas:** `tasks.md` · **Idioma:** pt-BR

## Em uma frase

Abrir o Quire e ver, entre projetos e cópias, qual spec precisa do autor e por quê (gate falho, revisão esperada, bloqueio, cópias divergentes, mudança desde a última leitura), com o estado calculado no núcleo a partir de uma convenção escrita, num app que cabe de 960 px a ultrawide e anda pelo teclado.

<!-- progress:start -->
| Fase | Repositório | Tarefas |
|---|---|---|
| 1: Lote 1, habilitadores | quire | 0/10 |
| 2: Lote 2, núcleo da triagem | quire | 0/5 |
| 3: Lote 3, Should | quire | 0/8 |
| 4: Lote 4, Could | quire | 0/3 |
| 5: Fechamento | quire | 0/2 |
| **Total** | | **0/28** |
<!-- progress:end -->

## Onde parou

- **Fase / tarefa:** Fase 1, T1 (A1a) escrita e aguardando a aprovação do autor
- **Concluídas:** nenhuma
- **Em andamento:** T1
- **Próximo passo:** T3 (C2) e T4 (C1), que não dependem da aprovação
- **Bloqueios:** T2 (A1b) espera a aprovação da convenção; os orçamentos do TEC-10 esperam a aprovação do autor antes de T11, T15 e T16 fecharem
- **Arquivos sem commit:** nenhum
- **Branch / worktree:** `feat/v0-4`, criada do `a4b00d6` da `feat/v0-3`

## Decisões pendentes do autor

1. Aprovar a convenção "Estado e atenção" (`docs/spec-format.md`), inclusive: notas "testes não rodados" e "fechamento pendente" ficam em `other` ou ganham a categoria `unverified`.
2. Aprovar o método e os orçamentos do TEC-10 (`design.md`).
3. Aprovar os limites L1 (< 1100 px) e L2 (< 800 px) do B7 (`design.md`).
4. Aprovar o orçamento global de 64 MB para as bases de diff (A3a).

## Journal

- 2026-12-10 · dev · Branch `feat/v0-4` criada do `a4b00d6` da `feat/v0-3`. Spec, design e tarefas escritos a partir das user stories v2.
- 2026-12-10 · dev · T1: inventário generalizado sobre as specs do Quire e um corpus privado no formato `exban`, lido localmente. No corpus privado as notas de tarefa são raras (6 em 1352 tarefas), o estado vem do `Status` e dos gates, e 29 de 52 resumos não têm `Bloqueios` (daí o estado "desconhecido"). Doze resumos escrevem "nenhum" seguido de observação: virou a regra "sem bloqueio com observação". A regra de "concluído" perdia plurais e "revisado pelo"; corrigida antes das contagens.
