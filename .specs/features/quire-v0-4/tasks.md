# QUIRE v0.4 — Tarefas

## Execução

- Repositório: quire
- Base: `feat/v0-3` no `a4b00d6` (a v0.3 ainda não está na `main`; a `feat/v0-4` acompanha a `feat/v0-3` por merge até lá)
- Verificação: full
- Paralelo: não
- E2E: manual (roteiro em T27) e cenário integrado de triagem no CI
- Idioma: pt-BR

## Execution Protocol (MANDATORY -- do not skip)

Siga o `AGENTS.md`. Implemente **uma tarefa por vez, na ordem dos lotes**. Antes de começar uma tarefa, releia os critérios de aceite dos IDs em `Requirement` e o texto completo da story em `v0-4-user-stories.md`. Rode o gate indicado; só depois marque `- [x]` e acrescente o hash curto do commit ao fim da linha. Tarefa de interface só vira `[x]` depois da revisão visual da Iris e da aprovação do autor; até lá a linha leva a nota `(gate passou, aguardando revisão visual)`. Se algo na spec ou no design não funcionar, **pare e registre no `summary.md` (Journal)**; não ajuste o teste ao resultado. Commits em Conventional Commits, em inglês, sem `Co-Authored-By`. Push e PR em rascunho só da `feat/v0-4`; merge, tag e release só com o autor.

---

**Spec**: `.specs/features/quire-v0-4/spec.md`
**Design**: `.specs/features/quire-v0-4/design.md`
**Status**: backlog aprovado em 2026-12-10; lote 1 aprovado (Iris, rodada 3); lote 2 em execução

**Condições obrigatórias da execução:**

1. A T2 (A1b) só começa depois de o autor aprovar a convenção da T1 (STA-05).
2. A T11 (A2a), a T15 (A3c) e a T16 (A4) só fecham com o orçamento do TEC-10 aprovado pelo autor (`design.md`). Aprovado em 2026-12-11: a mudança do A2a sobe para 75 ms no p95.
3. Nenhuma tarefa escreve em pasta de spec fora das gravações explícitas que já existem (TEC-07).
4. Fixtures sintéticas. As specs privadas usadas na T1 são lidas localmente, fora do repositório; só contagens e padrões generalizados entram aqui (TEC-08).
5. `quire-core` e `quire-cli` não dependem de Tauri.

## Comandos de gate

- **fase:** `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace --no-fail-fast && pnpm -r typecheck && pnpm -r test`
- **final:** o gate de fase + `pnpm --filter desktop build` + `cargo build --workspace --release` + `pnpm --filter desktop tauri build --bundles deb`
- **e2e:** roteiro manual de T27 sobre `fixtures/workspace`, com o binário de produção

## Plano de execução

### Fase 1: Lote 1, habilitadores

```
T1 → (autor aprova) → T2
T3   T4   T5   T6
T7 → T8
T9   T10
```

- [x] T1: Convenção de estado e inventário generalizado (A1a) (27a0709)
- [x] T2: Estado de tarefa e de spec no núcleo (A1b) (e464490) (aprovada na revisão visual da Iris, rodadas 1 a 3 em `revisao-v0-4-lote1.md`, sobre e8a78ff)
- [x] T3: Resultado de gate explícito no núcleo (C2) (f7a8b16) (aprovada na revisão visual da Iris, rodadas 1 a 3 em `revisao-v0-4-lote1.md`, sobre e8a78ff)
- [x] T4: Fila de varredura sem pedido perdido (C1) (fdf9fe7) (aprovada na revisão visual da Iris, rodadas 1 a 3 em `revisao-v0-4-lote1.md`, sobre e8a78ff)
- [x] T5: Verificação comum de escopo de arquivo (C4a) (3827bd2) (aprovada na revisão visual da Iris, rodadas 1 a 3 em `revisao-v0-4-lote1.md`, sobre e8a78ff)
- [x] T6: Armazenamento local descartável do estado do usuário (A3a) (20f2b11) (aprovada na revisão visual da Iris, rodadas 1 a 3 em `revisao-v0-4-lote1.md`, sobre e8a78ff)
- [x] T7: `--line-strong` e alvos mínimos (B6a) (7025584) (aprovada na revisão visual da Iris, rodadas 1 a 3 em `revisao-v0-4-lote1.md`, sobre e8a78ff)
- [x] T8: Token `--err` (B6b, cobre B1.4) (8c6d077) (aprovada na revisão visual da Iris, rodadas 1 a 3 em `revisao-v0-4-lote1.md`, sobre e8a78ff)
- [x] T9: Layout adaptável (B7, cobre B1.7). Inclui, da pré-revisão da Iris: a 960 px a barra de abas esconde as últimas abas sem indício; mostrar indicador de excesso ou menu (feito no `Tabs.tsx`, junto com a T10) (77890c4, dcf2ae9, 65a6f15; rodada 2 da Iris: `--scrim` por tema e Esc de qualquer foco em 01610fd) (aprovada na revisão visual da Iris, rodadas 1 a 3 em `revisao-v0-4-lote1.md`, sobre e8a78ff)
- [x] T10: Primitiva de teclado e abas (B4a) (6f6a455, ab92ac2, f30ee64, 66254d2; rodada 2 da Iris: aba que não cabe inteira só no menu "+n" em 3f13971) (aprovada na revisão visual da Iris, rodadas 1 a 3 em `revisao-v0-4-lote1.md`, sobre e8a78ff)

### Fase 2: Lote 2, núcleo da triagem

```
T11 → T12 → T13
T14 → T15 → (changed entra em T11/T12)
```

- [x] T11: Motor de sinais (A2a) (3ca1863: 6dc8999, 284020c, ac692a4) (orçamento TEC-10 e leituras aprovados pelo autor em 2026-12-11; sem superfície visual própria, a fila é a T12)
- [x] T12: Tela "Precisa de mim" (A2b) (a778e95: f843e17, e6ad0da, f88d69f, dd0329f, e581c30, 0dd3ab0; o `changed` da T15 entra na triagem no próprio merge; filtro de tipo quebra linha a 960 px em df155eb) (aprovada com ressalvas pela Iris no lote 2; ressalvas em 9db0961: 455eb22 a 5475e2a) (aprovada pela Iris na rodada 2 do lote 2)
- [x] T13: Retomar de onde parei (A2c) (e4e5d0b: e8a555e a ad0cdd5; demo em 402e9e4) (aprovada com ressalvas pela Iris na rodada 2 do lote 2; ressalvas em 2cf9c57: 3dc2f69 a 3ec400d, e 8140b8b) (aprovada com ressalvas leves na rodada 3, `revisao-v0-4-lote2-r3.md`; a quebra do caminho a 640 px é conferida na revisão da T31)
- [x] T14: Marcar o que eu vi (A3b) (a984265: 9bd28ea, 4a8cacc, 204a1de; ressalva 1 da Iris, detalhe da falha, em 94a60a9; ressalva 2, dica do "Visto", em f417059) (aprovada com ressalvas pela Iris; SEEN-01, SEEN-02 e SEEN-05 conferidos no app real com a T15)
- [x] T15: O que mudou desde o visto (A3c) (3fb1246: d03c324, 59709d3) (aprovada pela Iris no lote 2; cabe no orçamento TEC-10 de 150 e 300 ms)
- [x] T29: Ressalvas das rodadas 2 e 3 do lote 1 (Iris, `revisao-v0-4-lote1.md`): com painel ou gaveta abertos, o cabeçalho e a barra de status não escurecem sob o `--scrim` e os botões do cabeçalho parecem ativos sem responder; escurecer os dois junto com o fundo (ou mostrá-los desativados); o botão da barra lateral diz "Mostrar" com a gaveta aberta e precisa refletir o estado (Mostrar/Ocultar) e o `aria-expanded`; a 640 px CSS (960 com zoom de 150%) a trilha perde o nome da spec, que deve ter prioridade sobre o do projeto; o painel "Neste arquivo" tem uma parada de Tab por tópico e passa a foco rotativo (uma parada e setas, `useRovingFocus`); ao fechar um painel aberto por atalho com o foco no `body`, o foco volta a um lugar visível (de72c91: 7ce0d34, 3459b6b; rodada 3: fd4da35, 9569273; rodada 4: dica própria do app no cabeçalho e na faixa da spec em f417059; rodada 5: dica do app em todo controle clicável e sem dica por foco devolvido em b1b420a) (rodada 4 aprovada no cabeçalho e na faixa da spec; rodada 5 aprovada com ressalvas pela Iris na rodada 2 do lote 2; texto do erro da comparação em c3020d4; a conferência ao vivo, com mouse de verdade, fica no roteiro da T27)
- [x] T30: "database is locked" na barra de varredura (rodada 2): investigar se há concorrência real no SQLite (fila do C1 contra o armazenamento do A3a, ou leitura e gravação do índice), com um teste que reproduza; corrigir na origem (`busy_timeout`, WAL ou retry) e mostrar o motivo em pt-BR, não o texto cru do SQLite (ccfd965: d9986bf, d7d5a3e) (aprovada pela Iris na rodada 3)

### Fase 3: Lote 3, Should

```
T16 → T17 → T18
T19   T20   T21   T22   T23   T31
T12 → T32
```

- [x] T16: Faixa de estado no topo da spec (A4) (28a0f70: f147f8c a d2f07ab; TEC-10 dentro do orçamento; capturas em `v0-4-review/T16`) (aprovada com ressalvas pela Iris, `revisao-v0-4-T16-T20.md`; ressalvas em bb6a586, 6503e52 e 21c99cd: título da próxima task, "progresso indisponível neste projeto", altura a 150% e 200%, ações no "···" a 640 px CSS e o título cedendo antes de a faixa quebrar linha; capturas em `v0-4-review/T16/rodada2`) (aprovada pela Iris na rodada 2, `revisao-v0-4-T16-r2.md`, 54 capturas, as quatro ressalvas vistas ao vivo; a ressalva nova e o demo do erro foram para a T23)
- [x] T17: Tasks mais ágeis e sem painel vazio (B3). **Prioridade da pré-revisão do lote 1:** a 960 px o chip da nota reduz o título da tarefa a 3–5 caracteres; o título vem primeiro (chip abaixo dele ou com largura máxima) (59015b7: 02cbaeb a 3f8a923; capturas em `v0-4-review/T17`) (aprovada pela Iris, ao vivo a 960×700, 1280×800 e 1600×900 nos dois temas; a dica do "Ir para a próxima" desabilitado e a demo `gateserror` vão para o roteiro ao vivo da T27; o ponto que falta no aviso de gates ilegíveis foi para a T23)
- [x] T18: Teclado nas tasks e folha de atalhos (B4c). A folha inclui os atalhos do zoom (T31), da barra lateral (T20) e da fila (T32) (5b40a78: 2107d15 a 0ecc732; setas da folha em 9105f78 (6f2300f); demo `?demo=shortcuts`; capturas em `v0-4-review/T18`) (aprovada pela Iris, ao vivo a 100% e 150%; "task" virou "tarefa" nas linhas de ação da folha, com "Tasks" só no título da seção; a seta de Alt+←/→ nas dicas fica para a v0.5; o Espaço marcando com a edição de checkbox ligada e a dica de Alt+←/→ vão para o roteiro ao vivo da T27)
- [x] T19: Busca única na barra superior (B2) (41a6dee: b67a308 a d47f4d7; N = 3; capturas em `v0-4-review/T19`) (aprovada pela Iris, ao vivo a 960×700 em 100% e 150% e a 1280×800; Ctrl+Shift+F e a digitação rápida vão para o roteiro ao vivo da T27)
- [x] T20: Teclado na sidebar (B4b) (4153c91: 11b37ac a 8b91663; capturas do filtro em `v0-4-review/T20`) (aprovada pela Iris em 28a0f70, `revisao-v0-4-T16-T20.md`; o anel de foco do KSB-04 foi visto ao vivo nos dois temas e saiu do roteiro da T27; o foco no documento depois do Enter é intencional, em `design.md`)
- [x] T21: Salvar repetido não sobrescreve edição externa (C3) (e1a1574: 682b56c e ac5e534; sem superfície visual; o teste nativo de Windows roda só no CI `windows-latest`)
- [x] T22: Interface para links externos (C4b) (0eb62ae: ac228e1 a ee3d595; escolha por destino só na memória da sessão; capturas em `v0-4-review/T22`) (aprovada com ressalvas pela Iris, ao vivo a 960×700 em 100% e 150%, nas demos e no fluxo real; as duas ressalvas foram para a T23; SCU-05 e a dica do botão desabilitado vão para o roteiro ao vivo da T27)
- [x] T23: Restante da revisão de layout: B1.1, B1.2, B1.3, B1.5, B1.6. Mais as sugestões leves da pré-revisão do lote 1 (Iris): na aba "outros" (T5), o motivo de um arquivo fora da worktree também pelo teclado, não só no `title`, e uma mensagem para o estado vazio; no Estado local (T6), os botões "Esquecer" com cara de botão antes do hover. E da pré-revisão do lote 2 (Iris, T29): o projeto cede largura antes da spec na trilha em qualquer largura (a 960 px e 100% o nome da spec ainda corta com o projeto visível); o foco inicial de "Neste arquivo" vai ao tópico destacado, não ao último. E da revisão da T14 (Iris): a aba "outros" vira "+1" depois de carregar porque o `useEdges` do `Tabs.tsx` só observa o contêiner e mede antes das fontes; medir de novo em `document.fonts.ready` e observar as abas, não só a faixa. E da rodada 2 da T31 (Iris, `revisao-v0-4-T31-r2.md`), nesta ordem: (1) primeiro, a 200% em 960×700 o painel "Estado e ações" aberto ocupa a janela toda e não rola (`flex-none`, sem `max-height`); se algum conteúdo ficar fora de alcance é bug: dar rolagem própria ao painel ou limitar a altura dele; (2) editando a 200%, a barra do editor e o aviso da branch deixam o editor com ~31% da altura; (3) a 150% com um preset que usa `header_files`, os metadados abertos deixam o documento com ~36%; desde a revisão da T16 (6503e52) eles começam fechados abaixo de 600 px CSS de altura, então basta registrar; (4) a 200% o nome no cartão "Continuar" da cópia sumida encurta demais ("ACME-101-inv…") porque o aviso "Não está mais disponível" divide a linha. E da rodada 2 da T16 (Iris, `revisao-v0-4-T16-r2.md`): (1) o "···" da faixa de estado cai sozinho para a 2ª linha em algumas combinações (100% com 1120 px de largura, 110% com 960 e 1240, 150% com o lint indisponível); contar o "···" no piso de largura e deixar o gate e o lint truncarem antes; (2) criar o demo `?demo=statuserror`, que não existe na branch, para revisar o estado de erro da faixa aqui ou na T27. E da revisão da T17 (Iris): o aviso de gates ilegíveis (`TasksPanel.tsx`) sai colado, "erro ao ler o arquivo As tarefas continuam aqui…"; falta um ponto entre o motivo e a dica; a demo `gateserror` mostrou os dados reais no rig dela (conferir se a leitura real sobrescreve a demo). E da revisão da T19 (Iris, opcional): na paleta, a linha da spec no topo usa ícone de documento e o cabeçalho do grupo de trechos mostra a mesma spec com a chave em mono azul; visual levemente diferente para o mesmo item. E da revisão da T22 (Iris): (1) depois de "Abrir para leitura" no fluxo real, a barra do editor continua com o motivo da primeira carga ("o link aponta para fora da worktree e não foi aberto") em vez do motivo de edição ainda não permitida, contradizendo o painel; (2) com o destino mudado, a mesma ideia aparece duas vezes (texto do painel e aviso abaixo do botão), basta uma; opcional: caminho de destino longo quebra no meio da palavra. E da revisão da T32 (Iris): quando os ícones de "marcar como visto" e "pular" aparecem no hover ou no foco, o horário da linha fica cortado ("há" / "há ·"); esconder o horário nesse momento ou reservar o espaço (integrada em ace8101, 0557b68, a2cd36f, ef05ee5, 3dd55c9, 89e581e, 1ab8f7d e d712d22, com a correção do "Watcher desligado" na abertura; gate completo verde; capturas e índice em `v0-4-review/T23`; polimentos propostos para a v0.5 listados no índice) (aprovada pela Iris por capturas e código, `revisao-v0-4-T23.md`; o "Watcher desligado" ao abrir uma spec ~20 vezes vai para o roteiro ao vivo da T27; o toco "a." do projeto na trilha a 960 px fica para a v0.5)
- [x] T32: Pular e marcar como visto direto na fila (A2b, decisão do autor de 2026-12-11) (8acf987: b930dcb a 9268730; atalhos V e P; capturas em `v0-4-review/T32`) (aprovada com ressalvas pela Iris, ao vivo a 960 px e 150%; a ressalva do horário cortado foi para a T23; o V numa linha que pode ser marcada, com aviso, Desfazer e foco, vai para o roteiro ao vivo da T27, com uma fixture que tenha essa linha)
- [x] T31: Zoom do app (parte do B7; decisão do autor de 2026-12-10) (36ddac3: df86643 a 5ad2ab2; ressalvas em 82fd6dd e 0ad48b9; capturas em `v0-4-review/T31/rodada2`) (aprovada pela Iris na rodada 2, `revisao-v0-4-T31-r2.md`, ao vivo a 960×700 e 960×600 nos dois temas; as observações dela foram para a T23)

### Fase 4: Lote 4, Could (adiado para a v0.5)

> Adiado para a v0.5 em 2026-12-11 (decisão do Alfred, pela pressa do autor em fechar a v0.4; o autor pode reverter). As tarefas ficam aqui como registro e não bloqueiam a T27 nem a T28.

- [ ] T24: Copiar contexto para o agente (A5) (adiada para a v0.5)
- [ ] T25: Lint visível enquanto edito (B5) (adiada para a v0.5)
- [ ] T26: Criação atômica em todo "criar exclusivo" (C5) (adiada para a v0.5)

#### Para a v0.5: ressalvas do teste interativo da Iris (`teste-interativo-v0-4-iris.md`, 2026-12-11)

> Não bloqueiam a v0.4. Na v0.4 entraram só as correções triviais: o "Zoom N%" aparece por 2 s ao abrir com zoom salvo, e o painel de link externo leva o foco ao próximo botão depois de "Abrir para leitura", "Permitir edição" e "Fechar acesso".

- [x] Cabeçalho a 150% numa janela de 960 px: a trilha some e os ícones da direita (Preferências, coluna direita) são cortados. Esconder a trilha primeiro e reservar a largura dos ícones. **Feito na v0.4.2 (LZO-01).**
- [ ] "Alterações não salvas" que não some depois de um Ctrl+Z que volta ao texto salvo: não reproduzido nos testes (o estado sujo já compara o texto com o salvo, e um teste de regressão cobre o fluxo). Pedir os passos exatos (houve Ctrl+S antes?) e reproduzir no app real.
- [x] Zoom: mostrar "Zoom N%" fixo na barra de status enquanto o zoom for diferente de 100%, com o aviso breve só para anunciar a mudança (muda a ZOM-05). **Feito na v0.4.2 (LZO-06), sem o aviso com tempo.**
- [ ] Painel de link externo: depois de "Permitir edição" o foco vai para o editor; avaliar se deve ir para "Fechar acesso".

#### Para a v0.5: ressalvas da revisão visual da T33 e da A2b (`revisao-v0-4-T33-A2b.md`, 2026-12-11)

> Não bloqueiam a v0.4. Na v0.4 entrou só o espaço entre as entradas de "Entradas do config.toml para revisar", que antes se liam como um parágrafo só.

- [ ] A 960 px, "N avisos" e Ctrl+Shift+B não mostram nada, porque a coluna da direita fica escondida. Abrir a coluna (ou a gaveta) ao pedir os avisos. Consta como limite conhecido na nota da v0.4.0.
- [ ] A 320 px, cada aviso do config quebra em 3 ou 4 linhas. Encurtar o texto ou mostrar o escopo e a chave numa linha própria.
- [ ] A 960 px, o painel mostra dois botões X. Deixar um só.
- [ ] Fila: "Comparar as duas" fica rente à barra de status a 960 px. Resolver com `scroll-padding-bottom` na lista.
- [ ] Fila: a linha não tem chevron (›) indicando que abre algo.
- [ ] Contraste do botão desabilitado (como "Marcar como visto" sem efeito) está baixo; levar ao mínimo de 3:1.

#### Para a v0.5: ressalvas do teste de usuário do Wayne em `0ba1249` (`teste-usuario-v0-4-wayne-0ba1249.md`, 2026-12-11)

> Não bloqueiam a v0.4. O risco de salvar as Preferências por cima de uma config que o app não leu foi verificado: o app recusa o salvamento e as Preferências ficam desabilitadas; o teste `a_config_that_cannot_be_read_is_never_overwritten` cobre um preset em ciclo e um valor inválido numa chave que o próprio salvamento reescreveria.

- [ ] Config inválida mal explicada: o app abre vazio com "Nenhuma pasta de busca configurada" e a causa real fica só na linha laranja. Mostrar a causa no lugar do estado vazio, com o caminho do arquivo e a linha.
- [ ] A recusa do `QUIRE_INDEX` (caminho relativo ou dentro de `.specs`) só aparece no terminal, em inglês, sem janela. Mostrar numa janela, traduzida.
- [ ] O lint mostra códigos internos em inglês ("outside_repo", "does not resolve") para um link que existe. Traduzir e explicar o motivo.
- [x] Contagem divergente: o cabeçalho diz "3 versões" e a fila diz "2 versões entre 3 cópias". Usar a mesma contagem e as mesmas palavras nos dois. **Feito na v0.4.2 (FIL-03).**

#### Para a v0.5: limites conhecidos da auditoria do Cipher em `b6ab3f8` (`auditoria-v0-4-cipher-recheck3.md`, 2026-12-11)

> Não bloqueiam a v0.4 no cenário validado (uma pessoa, cache em disco local, perfil privado). As notas de versão, o README e o CHANGELOG já dizem que pastas sincronizadas não são detectadas e que a checagem do Windows é estrita.

- [ ] Política do Windows em perfis corporativos: um grupo com poder de alteração, um dono delegado ou uma entrada de tipo desconhecido leva à recusa mesmo quando a permissão efetiva é segura. Avaliar a permissão efetiva (permitir e negar juntos) e testar com OneDrive, perfil gerenciado e uma segunda conta real. Permissão efetiva feita na v0.4.2 (SKI-50); OneDrive, perfil gerenciado e segunda conta real seguem sem teste.
- [ ] Rota inteira no Windows: hoje a checagem cobre o pai imediato e a pasta de estado. Percorrer todos os antepassados, manter a identidade da pasta presa à mesma abertura durante a sessão e incluir `FILE_WRITE_ATTRIBUTES` na máscara de controle. Feito na v0.4.2 (SKI-50), aguardando o CI do Windows.
- [ ] Enumerações fora do leitor de escopo: `scan::list` ainda chama `read_dir` numa pasta que passou a apontar para fora, e o lint e o watcher têm enumerações próprias. Recusar a pasta antes de listar, como o histórico já faz na saída.
- [ ] Fluxo de temporários: a listagem e a remoção com clique usam o caminho da instância sem revalidar a pasta. Revalidar o escopo da pasta antes de listar e de remover.
- [ ] Migração de WAL legado: com `journal_mode=DELETE` o journal passa na checagem, mas a migração de um `seen.sqlite` antigo em WAL com acesso de uma segunda conta real não foi verificada. Cobrir com teste no Windows. Teste escrito na v0.4.2 (SKI-50, testes `win_03_*`), aguardando o CI do Windows; a segunda conta real segue sem teste.

#### Para a v0.5: ressalvas do teste de usuário do Wayne em `b6ab3f8` (`teste-usuario-v0-4-wayne-b6ab3f8.md`, 2026-12-11)

> Não bloqueiam a v0.4: sem regressão desde `0ba1249`, e pipes não travam nem o app nem o lint.

- [ ] Faixa do `quire open` presa (119d, só a parte visual): a faixa "Nenhuma spec encontrada para …" continua na tela quando uma linha sai da fila pelo watcher. Decidir quando ela some (ao navegar, ao mudar a fila ou depois de um tempo) e cobrir com teste.
- [ ] N5, pipe sem explicação: um pipe no lugar de um arquivo da spec some sem explicação. A spec fica "Sem tarefas", uma pasta cujo `spec.md` é pipe nem aparece, a fila só diz "N cópias sem estado reconhecido" e `quire lint` diz "0 spec(s)" sem motivo. Dizer "arquivo especial, não lido" na spec, na fila e no lint.

### Fase 5: Fechamento

```
T27 → T28
```

- [x] T33: Renomear o preset estruturado embutido para `sdd`, aceitando o nome antigo como apelido interno (não aparece na interface nem na documentação), com teste do apelido (decisão do autor de 2026-12-11) (feito: apelido, herança em ordem de dependência e aviso neutro `legacy_preset_*`; aprovada pela Iris em `revisao-v0-4-T33-A2b.md`)
- [ ] T27: Cenário integrado de triagem no CI, roteiro E2E, documentação e gate final. O roteiro inclui a janela de 960 px com zoom de 150% (cerca de 640 px CSS: painel e gaveta) e de 130% (cerca de 738 px CSS: painel e gaveta; o zoom anda em passos de 10%, então 125% não existe e 120% dá 800 px, exatamente no limite), para cobrir a gaveta do B7 (decisão do autor de 2026-12-10, em `design.md`), usando o zoom da T31, sem gancho. Inclui também uma conferência de 30 s com mouse de verdade, pedida pela Iris para fechar a T29: passar o mouse sobre o ✕ da vista do diff, uma aba, um `IconButton` e uma linha da fila; apertar Esc com um painel aberto; e conferir que a dica é a do app e não volta presa. E a fila da T32: marcar como visto e pular pelo botão e pelo atalho, desfazer, o grupo "Pulados (N)", um gate falho sem "Marcar como visto", e a volta de um item pulado quando surge algo novo nele (feito: cenário integrado no CI em `crates/quire-core/tests/triage_scenario.rs` e `apps/desktop/src-tauri/src/tests/triage_scenario.rs`, que achou e corrigiu dois bugs da triagem (a segunda ação no mesmo motivo respondia "gone"; arquivo legível de novo seguia "unreadable"); zero rede (`scripts/check-no-network.sh`) e Conventional Commits (`scripts/check-commits.sh`) no CI; USR-02 ligado no app; roteiro `docs/e2e.md` "## v0.4", README e CHANGELOG; gate final verde com build de release e .deb 0.4.0; abrir uma spec 20 vezes com o binário de release: "Watcher ativo" nas 20, nenhum "Watcher desligado" (`v0-4-review/T27/watcher-20x`). Falta: a parte ao vivo do roteiro com mouse de verdade e leitor de tela)
- [ ] T28: Validação dos três pacotes da candidata (C6, autor)

## Detalhamento das tarefas

### T1: Convenção de estado e inventário generalizado (A1a)

**What**: script de inventário que só imprime contagens; seção "Estado e atenção" em `docs/spec-format.md` com categorias, regra de Bloqueios, precedência, extensão no `config.toml`, frases recomendadas e cobertura.
**Onde**: `scripts/state-inventory.py`, `docs/spec-format.md`
**Depende de**: nada
**Requirement**: STA-01, STA-02, STA-03, STA-04, STA-05, STA-06
**Pronto quando**:
- o script lê só as pastas passadas e marca cobertura parcial quando uma falha;
- o documento não tem caminho, nome, trecho nem identificador real;
- o autor aprovou a convenção (registrado no Journal).
**Gate**: fase

### T2: Estado de tarefa e de spec no núcleo (A1b)

**What**: `state.rs` com categoria da nota, Bloqueios e tom do status; vocabulário no preset e no `config.toml`; `MetaStrip` consome o tom.
**Onde**: `crates/quire-core/src/state.rs`, `preset.rs`, `config.rs`, `parse/tasks.rs`, `lint/` (aviso de regra inválida), `apps/desktop/src/features/spec-view/MetaStrip.tsx`
**Depende de**: T1 aprovada
**Requirement**: STA-11, STA-12, STA-13, STA-14, STA-15, STA-16, STA-17
**Testes**: fixtures `generic` e `sdd` com saídas independentes; tabela de frases normalizadas; CRLF, acentos, nota longa, vários trechos.
**Pronto quando**:
- as duas fixtures fixam as três saídas independentes;
- nenhuma tela da interface tem regex própria de status;
- uma frase inválida no `config.toml` vira aviso do lint de config.
**Gate**: fase

### T3: Resultado de gate explícito no núcleo (C2)

**What**: `GateOutcome`, contagens de três estados, R2 com data válida, `GatesState` com vazio e ilegível; a aba Gates consome o núcleo.
**Onde**: `crates/quire-core/src/gate.rs`, `parse/jsonl.rs`, `src-tauri/src/commands.rs` (`get_gates`), `apps/desktop/src/features/logs-view/`
**Depende de**: nada
**Requirement**: GAT-01, GAT-02, GAT-03, GAT-04, GAT-05
**Testes**: tabela de resultado linha a linha; linha truncada fora dos totais e contada uma vez depois de completada; R2 com datas inválidas e empates; vitest dos três filtros; contrato sem `"fail"` na interface.
**Pronto quando**:
- a tabela de resultado passa linha a linha;
- `isFail` some da interface e a aba Gates mostra três contagens;
- vazio e ilegível aparecem como estados diferentes.
**Gate**: fase

### T4: Fila de varredura sem pedido perdido (C1)

**What**: `ScanQueue` puro com `request`/`finish` sob um só lock; worker em laço; erro do watcher com motivo na barra de status; medições no log de diagnóstico.
**Onde**: `src-tauri/src/live.rs`, `src-tauri/src/events.rs`, `crates/quire-core/src/watch.rs`, `apps/desktop/src/features/workspace/WorkspaceStatus.tsx`
**Depende de**: nada
**Requirement**: WAT-01, WAT-02, WAT-03, WAT-04
**Testes**: interlevação por `Barrier` dos dois lados do `finish`; erro e limpeza no pedido seguinte; vitest do motivo na barra.
**Pronto quando**:
- o teste de barreira falha no código antigo e passa no novo;
- o motivo de erro aparece na barra de status e some no pedido seguinte;
- as duas medições estão no Journal.
**Gate**: fase

### T5: Verificação comum de escopo de arquivo (C4a)

**What**: `scope::check` e `scope::open_checked`; todos os leitores e escritores passam por ele; estados "fora da worktree" e "link quebrado".
**Onde**: `crates/quire-core/src/scope.rs`, `refs.rs`, `write.rs`, `scan.rs`, `src-tauri/src/commands.rs`, `edit.rs`, `export_view.rs`
**Depende de**: nada
**Requirement**: SCP-01, SCP-02, SCP-03, SCP-04, SCP-05, SCP-06
**Testes**: links internos, externos e quebrados para Markdown e imagem; troca de destino entre verificar e abrir; junção no Windows (CI).
**Pronto quando**:
- um só módulo decide o escopo para leitura, escrita, scan e export;
- o teste da troca de destino passa;
- o CI do Windows passa com junção.
**Gate**: fase

### T6: Armazenamento local descartável (A3a)

**What**: `userstate` com `navigation.json` e `seen.sqlite` ao lado do índice; permissões; limites; esquecer; recriação; seção nas Preferências; README.
**Onde**: `crates/quire-core/src/userstate/`, `src-tauri/src/state.rs`, `apps/desktop/src/features/preferences/`, `README.md`
**Depende de**: nada
**Requirement**: USR-01, USR-02, USR-03, USR-04, USR-05, USR-06, USR-07, USR-08, USR-09
**Testes**: gravação atômica; permissões `0600`/`0700`; orçamento global e descarte das bases mais antigas; arquivo corrompido e de versão desconhecida; esquecer interrompido; disco cheio simulado; nenhum texto em log.
**Pronto quando**:
- os testes de permissão, limite, esquecer e recriação passam;
- as Preferências mostram o que fica guardado, onde e os limites;
- o README documenta o armazenamento.
**Gate**: fase

### T7: `--line-strong` e alvos mínimos (B6a)

**What**: token nos dois temas e nas duas cópias; controles usam o token; alvos de 24 px; tamanhos mínimos de texto.
**Onde**: `docs/design/tokens.css`, `apps/desktop/src/ui/tokens.css`, `ui/tokens.test.ts`, componentes de controle
**Depende de**: nada
**Requirement**: VIS-01, VIS-02, VIS-03, VIS-04, VIS-05
**Pronto quando**:
- `tokens.test.ts` cobre os pares de controle a 3:1;
- capturas para a Iris nos dois temas.
**Gate**: fase · revisão visual da Iris

### T8: Token `--err` (B6b)

**What**: `--err` e `--err-bg`; gate falho, lint de erro e falha ao salvar usam o token com ✕ e palavra; guia de design atualizado.
**Onde**: tokens, `docs/design/README.md`, aba Gates, painel de problemas, diálogo de salvar
**Depende de**: T7
**Requirement**: ERR-01, ERR-02, ERR-03, ERR-04, ERR-05, ERR-06
**Pronto quando**:
- `tokens.test.ts` cobre os pares de `--err`;
- capturas de cada superfície com erro e alerta lado a lado.
**Gate**: fase · revisão visual da Iris (matiz)

### T9: Layout adaptável (B7)

**What**: limites L1 (< 1100 px) e L2 (< 800 px), painéis com foco, Esc e `inert`, preferência só por escolha explícita, ultrawide centrado.
**Onde**: `apps/desktop/src/app/Shell.tsx`, `App.tsx`, `features/spec-view/SpecView.tsx`
**Depende de**: nada (a persistência usa a T6 quando ela existir; antes disso fica em memória)
**Requirement**: LAY-01, LAY-02, LAY-03, LAY-04, LAY-05, LAY-06, LAY-07
**Testes**: cada limite e vizinhos; foco no último controle, Esc e devolução; editor com texto não salvo durante o resize.
**Pronto quando**:
- os testes cobrem cada limite e os vizinhos;
- capturas da matriz UX-12 para a Iris.
**Gate**: fase · revisão visual da Iris (matriz UX-12)

### T10: Primitiva de teclado e abas (B4a)

**What**: `useRovingFocus`; `Tabs` e `Segmented` com o padrão ARIA; atalhos de aba só no componente ativo; cancelar a troca restaura seleção e foco.
**Onde**: `apps/desktop/src/ui/roving.ts`, `features/spec-view/Tabs.tsx`, `ui/Segmented.tsx`
**Depende de**: nada
**Requirement**: KBD-01, KBD-02, KBD-03, KBD-04, KBD-05
**Pronto quando**:
- `Tabs` e `Segmented` usam o hook;
- os testes de teclado e de cancelamento passam.
**Gate**: fase

### T11: Motor de sinais (A2a)

**What**: `triage` no núcleo com os oito sinais, agrupamento por R3, ordem, R4 e contadores do TEC-10.
**Requirement**: TRG-01, TRG-02, TRG-03, TRG-04, TRG-05, TRG-06, TRG-07, TRG-08, TRG-09
**Pronto quando**:
- os critérios citados em `Requirement` têm teste ou evidência na tabela de rastreabilidade.
**Gate**: fase

### T12: Tela "Precisa de mim" (A2b)

**What**: tela inicial com a fila, filtros, estados e teclado.
**Requirement**: QUE-01, QUE-02, QUE-03, QUE-04, QUE-05, QUE-06, QUE-07, QUE-08
**Pronto quando**:
- os critérios citados em `Requirement` têm teste ou evidência na tabela de rastreabilidade.
**Gate**: fase · revisão visual da Iris

### T13: Retomar de onde parei (A2c)

**What**: "Continuar", recentes e restauração da navegação pelo `navigation.json`.
**Requirement**: RES-01, RES-02, RES-03, RES-04, RES-05, RES-06, RES-07
**Pronto quando**:
- os critérios citados em `Requirement` têm teste ou evidência na tabela de rastreabilidade.
**Gate**: fase · revisão visual da Iris

### T14: Marcar o que eu vi (A3b)

**What**: marca de visto por cópia, par V1→V2, desfazer.
**Requirement**: SEEN-01, SEEN-02, SEEN-03, SEEN-04, SEEN-05, SEEN-06, SEEN-07, SEEN-08
**Pronto quando**:
- os critérios citados em `Requirement` têm teste ou evidência na tabela de rastreabilidade.
**Gate**: fase

### T15: O que mudou desde o visto (A3c)

**What**: marca "alterada", "Ver o que mudou" e o sinal `changed`.
**Requirement**: CHG-01, CHG-02, CHG-03, CHG-04, CHG-05, CHG-06, CHG-07
**Pronto quando**:
- os critérios citados em `Requirement` têm teste ou evidência na tabela de rastreabilidade.
**Gate**: fase · revisão visual da Iris

### T31: Zoom do app (B7)

**What**: zoom da página pelo app, para que a gaveta e os limites do B7 existam no binário (decisão do autor de 2026-12-10).
**Onde**: `getCurrentWebview().setZoom()`, com a permissão `core:webview:allow-set-webview-zoom` na capability (não vem em `core:webview:default`); preferência no mesmo lugar das preferências de layout (`navigation.json`); controle em Preferências; aviso na barra de status.
**Depende de**: T9
**Requirement**: ZOM-01, ZOM-02, ZOM-03, ZOM-04, ZOM-05, ZOM-06 (parte do B7, com a DoD de interface)
**Escopo**:
- `Ctrl+=` ou `Ctrl++` aumenta, `Ctrl+-` diminui, `Ctrl+0` volta a 100%;
- faixa de 80% a 200%, em passos de 10%;
- controle em Preferências com o valor atual;
- valor persistido entre sessões;
- indicação breve do nível ao mudar (aviso discreto na barra de status);
- atalhos próprios, não `zoomHotkeysEnabled`: no Linux e no macOS essa opção injeta um polyfill de 20% por passo (20% a 1000%) e no Windows liga o zoom nativo do WebView2, os dois fora da faixa e dos atalhos daqui;
- sem colisão com os atalhos da B4 e do CodeMirror.
**Pronto quando**:
- a 960 px com 150% a gaveta da sidebar aparece (cerca de 640 px CSS);
- a 130% o B7 segue os limites aprovados (125% não é um passo do zoom; ver a nota da T31 no `design.md`);
- a 200% em 960×700, a gaveta mostra projetos e a spec abre com pelo menos 60% da altura para o documento no modo Ler. "Estado e ações" permite acessar a faixa e os modos pelo teclado;
- a 130% e 150% em 960×700, a fila mostra o título e o primeiro motivo do primeiro card na abertura, com ou sem a cópia indisponível. Repetir a 150% em 960×600. "Ver mais" dá acesso aos demais recentes;
- nada de layout quebrado de 80% a 200% nas larguras da matriz UX-12;
- o zoom não interfere na exportação HTML e PDF.
**Gate**: fase · revisão visual da Iris

### T32: Pular e marcar como visto direto na fila (A2b)

**What**: ações por linha na fila "Precisa de mim": "Marcar como visto", com a marca e o desfazer da T14, e "Pular por agora", com o grupo recolhido "Pulados (N)" (decisão do autor de 2026-12-11).
**Onde**: `apps/desktop/src/features/queue`, `features/seen`; critério do "pular" em `design.md`, A2b.
**Depende de**: T12 (e a marca da T14)
**Requirement**: QAC-01, QAC-02, QAC-03, QAC-04, QAC-05, QAC-06
**Pronto quando**:
- os critérios citados em `Requirement` têm teste ou evidência na tabela de rastreabilidade;
- os atalhos entram na folha da T18 e no roteiro da T27.
**Gate**: fase · revisão visual da Iris

As tarefas dos lotes 3 a 5 ganham detalhamento quando o lote começar, depois de a spec receber o texto completo dos critérios.

## Rastreabilidade (UX-13)

Cada critério aponta para o teste que o prova ou para a evidência em `evidencias/<Id>/`. Preenchida conforme as tarefas fecham.

| Requisito | Tarefa | Teste ou evidência |
| --- | --- | --- |
| STA-01 a STA-06 | T1 | `scripts/state-inventory.py`, `docs/spec-format.md` "Estado e atenção" |
| STA-11 a STA-17 | T2 | — |
| GAT-01 a GAT-05 | T3 | — |
| WAT-01 a WAT-04 | T4 | — |
| SCP-01 a SCP-06 | T5 | — |
| USR-01 a USR-09 | T6 | `crates/quire-core/src/userstate/seen.rs` (USR-02: `usr_02_the_first_scan_runs_once_per_new_store_and_survives_a_restart`, `usr_02_a_version_2_store_is_upgraded_as_already_scanned`, `usr_02_a_forget_keeps_whether_the_first_scan_ran`), `apps/desktop/src-tauri/src/user_state.rs` e `main.rs` (`usr_02_the_first_scan_pins_every_file_as_seen_without_text`); demais USR pelos testes de `userstate/` (T6) |
| VIS-01 a VIS-05 | T7 | — |
| ERR-01 a ERR-06 | T8 | — |
| LAY-01 a LAY-07 | T9 | — |
| KBD-01 a KBD-05 | T10 | — |
| TRG-01 a TRG-09 | T11 | `crates/quire-core/src/triage/tests.rs`, `crates/quire-core/tests/triage.rs` (TEC-10: contadores e tempos) |
| QUE-01 a QUE-08 | T12 | `apps/desktop/src/features/queue/queue.test.tsx`, `apps/desktop/src-tauri/src/main.rs` (`triage_queue_filters_by_intersection_and_resolves_in_the_same_copy`, `the_queue_lists_a_copy_changed_since_seen_until_it_is_seen_again`); QUE-08: capturas em `v0-4-review/T12`, aguardando a Iris |
| RES-01 a RES-07 | T13 | `crates/quire-core/src/userstate/resume.rs` (testes), `crates/quire-core/src/userstate/navigation.rs` (migração v1→v2), `crates/quire-core/tests/resume.rs`, `crates/quire-core/src/config.rs`, `apps/desktop/src-tauri/src/resume_view.rs`, `apps/desktop/src-tauri/src/main.rs`, `apps/desktop/src/features/resume/resume.test.tsx`, `apps/desktop/src/features/settings/Preferences.test.tsx` |
| SEEN-01 a SEEN-08 | T14 | `crates/quire-core/src/userstate/reading.rs` (testes), `apps/desktop/src-tauri/src/main.rs`, `apps/desktop/src/features/seen/seen.test.tsx` |
| CHG-01 a CHG-07 | T15 | `crates/quire-core/src/userstate/changes.rs` (testes), `crates/quire-core/tests/changes.rs` (CHG-07 e TEC-10), `apps/desktop/src-tauri/src/main.rs`, `apps/desktop/src/features/seen/changed.test.tsx` |
| RTY-01 a RTY-05 | T21 | `crates/quire-core/src/write.rs` (`rty01_…` a `rty04_…`; `rty05_a_native_lock_released_during_the_wait` só no Windows); janela que sobra em `docs/e2e.md`, "Conflito com o agente" |
| BAR-01 a BAR-07 | T16 | `crates/quire-core/src/status.rs` (testes de R1 e R2), `crates/quire-core/tests/status.rs` (BAR-07 e TEC-10: `tec10_strip_reads_at_most_two_files`, `tec10_strip_timing`), `apps/desktop/src-tauri/src/main.rs`, `apps/desktop/src/features/spec-status/strip.test.tsx`, `apps/desktop/src/features/spec-view/SpecView.test.tsx`, `apps/desktop/src/features/tasks-view/model.test.ts`; capturas em `v0-4-review/T16` |
| TSK-01 a TSK-06 | T17 | `apps/desktop/src/features/tasks-view/TasksPanel.test.tsx`, `states.test.tsx`, `model.test.ts` (TSK-05), `store.test.ts`, `checkbox.test.tsx`, `apps/desktop/src/features/logs-view/GatesPanel.test.tsx` (TSK-03), `apps/desktop/src/features/logs-view/store.test.ts` (TSK-06); capturas em `v0-4-review/T17` |
| SCU-01 a SCU-05 | T22 | `crates/quire-core/src/scope.rs` (`external_destinations_are_resolved_and_read_only_when_chosen`, `a_choice_does_not_follow_a_repointed_link`, `a_chosen_read_swapped_after_the_open_is_refused`), `crates/quire-core/src/write.rs` (`writes_to_a_chosen_destination_need_the_same_destination`), `apps/desktop/src-tauri/src/main.rs` (`external_links_open_only_by_a_choice_for_their_destination`, SCU-05), `apps/desktop/src/features/spec-view/external.test.tsx`, `apps/desktop/src/features/export/build.test.ts` e `export.test.tsx` (SCU-03); Windows (`junction_destinations_follow_the_same_policy`) só no CI; capturas em `v0-4-review/T22` |
| FND-01 a FND-06 | T19 | `apps/desktop/src/features/palette/find.test.tsx` (FND-01 a FND-05), `apps/desktop/src/features/palette/readonly.test.ts` (FND-06), `apps/desktop/src/features/search/search.test.tsx` (FND-03 e FND-05 na busca em tela cheia), `apps/desktop/src/App.regression.test.tsx` (Ctrl+Shift+F); capturas em `v0-4-review/T19` |
| KSB-01 a KSB-04 | T20 | `apps/desktop/src/features/workspace/SidebarKeyboard.test.tsx`, `apps/desktop/src/features/workspace/keyboard.test.ts` (`focusAfterRemoval`), `apps/desktop/src/features/workspace/Sidebar.test.tsx`; capturas do filtro em `v0-4-review/T20`; anel de foco do KSB-04 visto ao vivo pela Iris (`revisao-v0-4-T16-T20.md`); leitor de tela ao vivo (roteiro da T27) |
| KTS-01 a KTS-04 | T18 | `apps/desktop/src/features/tasks-view/keyboard.test.tsx` (KTS-01 e KTS-02, com hash do arquivo), `apps/desktop/src/features/shortcuts/ShortcutSheet.test.tsx` (KTS-03 e KTS-04, com CodeMirror real), `apps/desktop/src/features/shortcuts/catalog.test.ts` (QAC-06: sem colisão e cada entrada igual ao tratador real); folha ao vivo, AltGr real e leitor de tela no roteiro da T27 |
| QAC-01 a QAC-06 | T32 | `crates/quire-core/src/triage` (`only_changed_is_cleared_by_seeing`), `apps/desktop/src-tauri/src/main.rs` (`the_queue_marks_a_changed_row_seen_with_the_seen_undo`), `apps/desktop/src/features/queue/queue-actions.test.tsx`; capturas em `v0-4-review/T32` |
| ZOM-01 a ZOM-06 | T31 | `apps/desktop/src/app/zoom.test.tsx`, `apps/desktop/src/app/layout.test.tsx` (ZOM-06), `crates/quire-core/src/userstate/navigation.rs` (`zom_02_…`, `zom_03_…`), `apps/desktop/src-tauri/src/main.rs`, `apps/desktop/src/features/settings/Preferences.test.tsx`; ao vivo no WebKitGTK em `v0-4-review/T31` |
| Renomeação do preset (decisão 2026-12-11) | T33 | testes do apelido em `crates/quire-core/src/config.rs`; README e `docs/spec-format.md` |
| LED-01 a LED-06 | T25 | adiado para a v0.5 (2026-12-11) |
| CTX-01 a CTX-09 | T24 | adiado para a v0.5 (2026-12-11) |
| ATM-01 a ATM-04 | T26 | adiado para a v0.5 (2026-12-11) |
