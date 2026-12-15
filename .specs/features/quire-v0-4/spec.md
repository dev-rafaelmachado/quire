# QUIRE v0.4 — Triagem

**Idioma:** pt-BR

**Repositório:** `quire`: `crates/quire-core` (estado de tarefa e de spec, resultado de gate, escopo de arquivo, sinais, estado do usuário), `apps/desktop` (tela "Precisa de mim", layout adaptável, teclado, tokens, shell Tauri), `docs/`, `fixtures/`, `scripts/`, `.github/workflows/`
**Data:** 2026-12-10
**Status:** backlog aprovado pelo autor em 2026-12-10 (v2 das user stories, premissas E1 e E2 confirmadas). Execução por lotes; a A1b só começa depois de o autor aprovar a convenção da A1a
**Complexidade:** Large. Verificação: `full` (estado novo no disco do usuário, leitura de repositórios do usuário, tela inicial nova, mudanças no watcher)

## Fontes

- **Backlog aprovado:** `OpenBot/Shared/quire/v0-4-user-stories.md` (v2, Wayne, 2026-12-10), fora do repositório. É a fonte de verdade de cada critério; esta spec dá um ID a cada um e diz onde ele é testado. Quando a redação daqui e a de lá divergirem, vale a de lá e esta spec é corrigida.
- **Revisões:** a revisão do Cipher (incorporada na v2 das stories) e `revisao-layout.md` da Iris (RL-01 a RL-19). Os 12 itens "corrigir já" fecharam na v0.3 (`312cd5a`); os outros 7 entram aqui (B1, B6b, B7).
- **v0.3:** `.specs/features/quire-v0-3/`: cadeia até a evidência (`evidence.rs`), lint (`lint/`), histórico, export e o backlog decidido para a v0.4.
- **Formato das pastas de spec:** `docs/spec-format.md`. A seção nova "Estado e atenção" nasce na A1a.
- **Design visual:** `docs/design/README.md` e `docs/design/tokens.css`.
- **Convenções do projeto:** `AGENTS.md`.

## Problema

Com várias specs em vários repositórios e worktrees, o autor abre o Quire e não sabe qual spec precisa dele: um gate que falhou, uma tarefa esperando revisão visual, um bloqueio escrito pelo agente, cópias que divergiram ou um arquivo que mudou desde a última leitura. Hoje ele descobre abrindo spec por spec. Além disso, o estado vem de texto livre e regras espalhadas pela interface (o tom do chip de status é uma regex em português; a aba Gates decide aprovado/falho por conta própria), e o watcher pode perder a última mudança.

## Objetivos

- Ao abrir o app, mostrar uma fila "Precisa de mim", entre projetos e cópias, com o motivo em palavras e a origem que o motivo aponta, sem inventar estado.
- Tirar do texto livre só o que for confiável, por uma convenção escrita e aprovada pelo autor, com `desconhecido` quando não souber.
- Saber o que o autor já viu e mostrar o que mudou desde então, num cache privado e descartável.
- Ler a mesma regra (próxima tarefa, último gate, resultado de gate) em todas as telas.
- Caber de 960 px a ultrawide e de 90% a 150% de zoom, e operar tudo pelo teclado.

## Fora de escopo da v0.4

Tudo o que a seção 8 das stories lista: A6 (resumo de diferenças por requisito, v0.5), CLI com JSON e MCP somente leitura (v0.5), revisão com comentários ancorados, preset Spec Kit, presets declarativos, vínculo entre specs de repositórios distintos, relatório de rastreabilidade para CI, kanban, Jira por API, tray e atalho global, vitrine open source e a "devolução ao agente". O lote 4 (B5, A5 e C5) também foi adiado para a v0.5 em 2026-12-11. Nenhuma story escreve em pasta de spec além das gravações explícitas que já existem (editor e "Criar arquivo"), tratadas em C3 e C5.

## Premissas

- **P1:** a interface só mostra estado calculado no núcleo. Nenhuma tela tem regra própria para gate, próxima tarefa ou bloqueio (R1–R4 das stories).
- **P2:** a identidade de um item é projeto + spec + cópia (branch/worktree) + origem (R3). Chaves iguais em repositórios diferentes são projetos diferentes.
- **P3:** o estado do usuário (navegação e "visto") mora num armazenamento privado, fora de qualquer repositório, no mesmo diretório do índice (inclusive quando o índice tem caminho configurado). Apagar esse armazenamento não perde spec nem configuração.
- **P4 (E1, confirmada):** tarefa concluída sem commit registrado não gera sinal; fica "não verificável" no detalhe.
- **P5 (E2, confirmada):** `gates.jsonl` e `lessons.jsonl` ficam fora do "visto" (nem hash, nem texto).
- **P6:** dados reais de um corpus privado só são lidos localmente na A1a. Só padrões generalizados (frases normalizadas, contagens, categorias) entram no repositório (TEC-08).

## Decisões do autor

- **A3 aceita** (2026-12-10): "visto" com impressão digital e a última versão vista no cache local descartável, com "Esquecer o que vi", "Marcar como não visto" e a primeira execução contando tudo como visto. Efeito: USR, SEEN, CHG.
- **B6 aceita com restrições:** `--err` só em falhas, com ícone e palavra, nunca nos diffs, matiz da Iris, guia atualizado na story. Efeito: ERR.
- **B6a Must, B6b Should no lote 1.**
- **E1 e E2 confirmadas** (P4, P5).
- **Convenção de estado (A1a) e orçamentos do TEC-10 aprovados** (2026-12-10); a mudança do A2a sobe para 75 ms no p95 (2026-12-11, `design.md`).
- **Ações na fila** (2026-12-11): "Pular por agora" e "Marcar como visto" direto na fila entram na v0.4 (T32). Efeito: QAC.
- **Lote 4 fica na v0.4** (2026-12-11): T24 a T26.
- **Preset estruturado renomeado para `sdd` na v0.4** (2026-12-11): o nome antigo continua aceito no `config.toml` só como apelido interno, sem aparecer na interface nem na documentação (T33).

## Histórias de usuário

Cada critério abaixo resume o critério de mesmo número da story; o texto completo está nas stories. O sufixo do ID segue a numeração da story.

### Lote 1: habilitadores

#### A1a: padrão de estado documentado (Must)

1. QUANDO o inventário roda ENTÃO DEVE ler só as pastas indicadas e marcar cobertura parcial quando uma não puder ser lida. <!-- STA-01 -->
2. QUANDO o documento é publicado em `docs/spec-format.md` ("Estado e atenção") ENTÃO DEVE usar padrões generalizados e exemplos sintéticos, com cobertura e erros por categoria, sem caminhos, trechos ou identificadores reais. <!-- STA-02 -->
3. O documento DEVE trazer categorias (`review`, `ci`, `blocked`, `other`), a regra de `Bloqueios` (vazio ou palavra de "nenhum" = sem bloqueio; texto = bloqueio; campo ausente = desconhecido), a precedência entre notas e como estender o vocabulário por preset e por projeto. <!-- STA-03 -->
4. QUANDO uma nota não casa com nenhum padrão ENTÃO fica `other`, visível e sem virar sinal. <!-- STA-04 -->
5. A A1b NÃO DEVE começar antes de o autor aprovar a convenção. <!-- STA-05 -->
6. O documento DEVE trazer frases recomendadas para quem escreve specs. <!-- STA-06 -->

#### A1b: estado de tarefa e de spec no núcleo (Must)

1. QUANDO há uma fixture por preset (`generic` e `sdd`) ENTÃO o teste DEVE fixar saídas independentes para nota da tarefa, bloqueio da spec e status do cabeçalho. <!-- STA-11 -->
2. QUANDO a nota é `(gate passou, aguardando revisão visual)` ENTÃO categoria `review` com o texto original; `(aguardando CI)` → `ci`; sem nota, nenhuma categoria. <!-- STA-12 -->
3. QUANDO a nota está fora do vocabulário ENTÃO `other`, texto preservado, sem erro. <!-- STA-13 -->
4. QUANDO `Bloqueios` é "nenhum" ENTÃO "sem bloqueio"; com frase, "bloqueio" + texto; campo ausente ou sem `summary.md`, `desconhecido`. <!-- STA-14 -->
5. QUANDO duas regras se aplicam ENTÃO vale a precedência aprovada; uma regra inválida no `config.toml` vira aviso do lint de config e não altera as demais; o mais específico (projeto > preset) vence. <!-- STA-15 -->
6. O tom do chip de status DEVE vir do vocabulário do preset, com tom neutro e "não reconhecido" quando faltar. <!-- STA-16 -->
7. Maiúsculas, acentos, nota longa, várias notas e CRLF DEVEM ser cobertos. <!-- STA-17 -->

#### C2: resultado de gate explícito (Must)

1. Para cada linha da tabela de resultado das stories ENTÃO o núcleo DEVE devolver aprovado, falho ou desconhecido; núcleo, filtros da aba Gates, fila e faixa usam a mesma tabela. <!-- GAT-01 -->
2. QUANDO uma linha JSONL está truncada ENTÃO fica visível por aviso com número de linha, fora dos totais, sem alterar o último gate nem gerar `unreadable`; completada, conta uma vez. <!-- GAT-02 -->
3. Totais e filtros DEVEM mostrar aprovado, falho e desconhecido com ícone e texto. <!-- GAT-03 -->
4. A interface NÃO DEVE ter regra própria de resultado (`logs-view/store.ts` consome o núcleo). <!-- GAT-04 -->
5. Sem `gates.jsonl` ENTÃO "nenhum gate registrado", diferente de "gates ilegíveis" com motivo. <!-- GAT-05 -->

#### C1: o watcher entrega a última mudança (Must)

1. QUANDO um pedido chega no instante em que a thread decide encerrar ENTÃO o pedido DEVE ser atendido, provado por interlevação controlada por barreira (sem `sleep`). <!-- WAT-01 -->
2. A decisão "repetir ou ociosa" DEVE ocorrer numa única seção protegida pelo mutex. <!-- WAT-02 -->
3. QUANDO a thread falha ENTÃO o erro aparece na barra de status e o pedido seguinte conclui e limpa o erro. <!-- WAT-03 -->
4. O tempo do evento até a atualização da fila e o intervalo de polling DEVEM ser medidos e registrados separadamente, sem regressão no polling. <!-- WAT-04 -->

#### C4a: verificação comum de escopo de arquivo (Must)

1. Link com destino dentro da worktree funciona como hoje. <!-- SCP-01 -->
2. Link com destino externo DEVE ser excluído por padrão da triagem, do "visto", do contexto copiado e do export, para Markdown e imagens. <!-- SCP-02 -->
3. Link quebrado DEVE ter estado próprio, sem tocar o destino. <!-- SCP-03 -->
4. QUANDO o destino muda entre a seleção e o uso ENTÃO a escolha é invalidada e a verificação roda de novo. <!-- SCP-04 -->
5. A verificação DEVE ser única e compartilhada por leitura, escrita, scan, export e A2/A3/A5. <!-- SCP-05 -->
6. Testes com links internos, externos e quebrados em Linux e Windows (junções). <!-- SCP-06 -->

#### A3a: armazenamento local descartável (Must)

1. Gravação atômica em armazenamento privado, fora de repositório e da pasta da spec, no mesmo diretório configurado do índice; local documentado. <!-- USR-01 -->
2. A primeira varredura DEVE fixar a referência por impressão digital, sem copiar texto nunca exibido. <!-- USR-02 -->
3. Só Markdown ≤ 2 MB, no máximo a última versão vista, com orçamento global; ao estourar, descarta as bases mais antigas ("diff indisponível"). <!-- USR-03 -->
4. Arquivos e temporários do cache com permissão só do dono; texto de snapshot fora de logs e diagnósticos. <!-- USR-04 -->
5. Arquivo ausente, corrompido ou de versão desconhecida abre vazio, registra a corrupção sem conteúdo e recria. <!-- USR-05 -->
6. Preferências DEVEM mostrar o que fica guardado, onde e os limites, com "Esquecer o que vi", "Esquecer o estado" e o interruptor "Lembrar o que vi". <!-- USR-06 -->
7. Esquecer durante uma gravação e depois de reiniciar NÃO DEVE deixar versão anterior recuperável. <!-- USR-07 -->
8. Disco cheio ou sem permissão mantém a última base íntegra e avisa na barra de status. <!-- USR-08 -->
9. README documenta o que o Quire guarda; sem rede. <!-- USR-09 -->

#### B6a: bordas de controle e alvos mínimos (Must)

1. `--line-strong` nos dois temas com contraste ≥ 3:1 nos pares usados, inclusive foco e seleção; `tokens.test.ts` cobre. <!-- VIS-01 -->
2. Filtro, selects, `Segmented` e checkboxes usam `--line-strong`. <!-- VIS-02 -->
3. Chips clicáveis, seta de expandir falha e fechar nota com alvo ≥ 24×24 px. <!-- VIS-03 -->
4. Nenhum texto corrido abaixo de 12 px; chips de 11 px com `font-medium`. <!-- VIS-04 -->
5. Token em `docs/design/tokens.css` e na cópia do app. <!-- VIS-05 -->

#### B6b: token de erro `--err` (Should)

1. `--err` e `--err-bg` nos dois temas, matiz da Iris, texto ≥ 4.5:1 e ícone ≥ 3:1. <!-- ERR-01 -->
2. Gate falho, lint de erro e falha ao salvar usam `--err` com ✕ e palavra; `--warn` continua em nota bloqueada, EOL misto, não salvo e versões divergentes. Exceção decidida pelo autor em 2026-12-10: a nota de revisão ("espera pessoa") é azul (`--acc`), porque laranja fica só para problema; ela e o chip de requisito, também azul, se distinguem por ícone e palavra. <!-- ERR-02 -->
3. Diffs continuam azul e laranja. <!-- ERR-03 -->
4. Na fixture mista, falho e aguardando revisão se distinguem por ícone e palavra. <!-- ERR-04 -->
5. `docs/design/` documenta o token e a exceção, na própria story. <!-- ERR-05 -->
6. Capturas de cada superfície com erro e alerta lado a lado. <!-- ERR-06 -->

#### B7: layout adaptável (Must)

1. O design DEVE documentar dois limites em pixels CSS (coluna direita vira painel; sidebar recolhível), e o teste cobre cada limite e seus vizinhos. <!-- LAY-01 -->
2. A 960×600 em 150% (~640 px), o painel abre pelo teclado, chega ao último controle, fecha com Esc e devolve o foco. <!-- LAY-02 -->
3. Painel fechado fora da navegação e da árvore acessível; modal deixa o fundo inativo. <!-- LAY-03 -->
4. Redimensionar durante edição ou conflito preserva texto e posição em memória, sem salvar nem gravar rascunho. <!-- LAY-04 -->
5. Só a escolha explícita de recolher é persistida. <!-- LAY-05 -->
6. A 3440 px o conteúdo fica centrado com larguras máximas. <!-- LAY-06 -->
7. Botão de recolher com `aria-label` e dica do atalho. <!-- LAY-07 -->

#### B4a: primitiva de teclado e abas (Should)

1. ←/→, Home e End em `tablist` e `Segmented` seguem o padrão ARIA (um `tabIndex=0`). <!-- KBD-01 -->
2. `Ctrl+1…5`, `Ctrl+[` e `Ctrl+]` trocam a aba, só no componente ativo. <!-- KBD-02 -->
3. Com texto não salvo, cancelar a troca restaura seleção e foco. <!-- KBD-03 -->
4. Sem conflito com atalhos do sistema/WebKitGTK. <!-- KBD-04 -->
5. Utilitário genérico e testado, reusado por B4b e B4c. <!-- KBD-05 -->

### Lote 2: núcleo da triagem

#### A2a: motor de sinais (Must)

Sinais e pesos: `gate-failed` 1, `unreadable` 1, `lint-error` 2, `blocked` 3, `awaiting-review` 4, `diverged` 5, `done-without-gate` 6, `changed` 7 (só com A3c). Notas `ci` ficam em "Esperando outra coisa".

1. Cada sinal usa só as suas entradas, na mesma cópia; um caso por sinal na fixture. <!-- TRG-01 -->
2. Entrada ausente deixa `desconhecido` só o resultado dependente; lint confirmado continua visível. <!-- TRG-02 -->
3. Falha ao ler gates emite `unreadable` uma vez e retira conclusões antigas sobre gates; linha truncada segue C2. <!-- TRG-03 -->
4. `done-without-gate`: dispara para tarefa concluída com commit e histórico legível sem aprovação; com duas tarefas do mesmo critério e só uma aprovada, só a outra; sem commit, não dispara (E1). <!-- TRG-04 -->
5. Agrupamento por projeto e spec (R3), ordem por menor peso, data mais recente e identidade estável; um motivo de divergência por grupo. <!-- TRG-05 -->
6. Chaves iguais em repositórios diferentes viram grupos distintos. <!-- TRG-06 -->
7. Acionar um motivo aplica R4. <!-- TRG-07 -->
8. Arquivo ilegível vira `unreadable` com motivo. <!-- TRG-08 -->
9. TEC-10: orçamento aprovado antes de implementar, ≥ 300 specs, contadores de incrementalidade no CI. <!-- TRG-09 -->

#### A2b: tela "Precisa de mim" (Must)

1. Sem spec ativa, a tela inicial mostra a fila agrupada, com motivo, ícone, projeto, caminho relativo, branch·worktree e há quanto tempo. <!-- QUE-01 -->
2. Clique ou Enter abre a cópia certa por R4; Alt+← volta à fila com filtros, foco e posição. <!-- QUE-02 -->
3. Filtros por projeto e tipo combinam por interseção, como chips com "limpar". <!-- QUE-03 -->
4. Estados distintos: carregando, filtro sem resultado, raiz inacessível, vazio verificado, sem workspace e parcial. <!-- QUE-04 -->
5. Resposta antiga ou de outro filtro é descartada. <!-- QUE-05 -->
6. `desconhecido` nunca cria linha; resumo opcional de specs sem estado reconhecido. <!-- QUE-06 -->
7. ↑/↓, Enter e `/`; nome acessível com spec, motivo e cópia. <!-- QUE-07 -->
8. DoD 2A completa. <!-- QUE-08 -->

#### A2c: retomar de onde parei (Must)

1. "Continuar" com a última spec e as 8 recentes. <!-- RES-01 -->
2. Preferência "Ao abrir"; `quire open` e `quire .` têm prioridade, com teste da restauração pendente. <!-- RES-02 -->
3. Persistência por identidade (R3), estável após reconstruir o índice. <!-- RES-03 -->
4. Destino desaparecido oferece só alternativas do mesmo projeto, por escolha do usuário. <!-- RES-04 -->
5. Raiz retirada do escopo some dos recentes. <!-- RES-05 -->
6. Cache limpo começa com "Ainda não há recentes". <!-- RES-06 -->
7. Projetos recolhidos, filtros, colunas e recentes da paleta voltam como estavam. <!-- RES-07 -->

#### A3b: marcar o que eu vi (Must)

1. Com V1 vista e V2 gravada, abrir pela fila captura o par V1→V2 antes de avançar a marca; V2 só em memória. <!-- SEEN-01 -->
2. V3 durante o par indica "nova versão" sem substituir o par. <!-- SEEN-02 -->
3. A marca avança só para a versão do disco exibida; nunca buffer não salvo nem versão oculta por conflito. <!-- SEEN-03 -->
4. Leitura falha mantém o último hash e marca indisponível. <!-- SEEN-04 -->
5. Arquivo acima do limite guarda só o hash. <!-- SEEN-05 -->
6. Só Markdown da spec; JSONL fora (E2). <!-- SEEN-06 -->
7. "Marcar como não visto" e "Marcar tudo como visto" com desfazer; uma cópia não marca outra. <!-- SEEN-07 -->
8. Falha de gravação avisa e o app segue. <!-- SEEN-08 -->

#### A3c: o que mudou desde o visto (Must)

1. Marca "alterada" na sidebar, na aba e na fila (`changed`), com há quanto tempo. <!-- CHG-01 -->
2. "Ver o que mudou" usa o diff do histórico e não consome a base. <!-- CHG-02 -->
3. Funciona com alterações sem commit. <!-- CHG-03 -->
4. Arquivo nunca aberto ou base descartada: "mudou, diff indisponível" com motivo. <!-- CHG-04 -->
5. Estados carregando, vazio e erro. <!-- CHG-05 -->
6. Marcar a cópia A não limpa a cópia B divergente. <!-- CHG-06 -->
7. TEC-10 com contadores. <!-- CHG-07 -->

### Lote 3: UX e robustez

#### A4: faixa de estado no topo da spec (Should)

1. A faixa mostra progresso, "Próxima Txx" (R1; sem pendente, "concluído"), "Último gate ✕/✓/?" (R2) e a contagem de problemas; cada item leva à tarefa, ao gate ou ao painel. A mesma regra vale no painel de tasks, na triagem e em B3. <!-- BAR-01 -->
2. Trocar de cópia invalida as respostas pendentes da cópia anterior (UX-09). <!-- BAR-02 -->
3. Carregando, cada item tem esqueleto próprio e a faixa não muda de altura. <!-- BAR-03 -->
4. `tasks.md` ausente, `gates.jsonl` ausente ou ilegível e lint em erro dizem "sem tasks", "nenhum gate registrado", "gates ilegíveis" e "lint indisponível"; os outros itens seguem. <!-- BAR-04 -->
5. Histórico, Exportar e "Citado por" ficam num menu "···" operável pelo teclado; os metadados do cabeçalho, numa linha secundária recolhível. <!-- BAR-05 -->
6. A 960 px com 150% os itens passam para uma segunda linha ou colapsam em menu, sem corte; hashes e branches longos seguem UX-08. <!-- BAR-06 -->
7. TEC-10 aplicado (tasks, gates e lint ao abrir); se o orçamento estourar, carregar sob demanda sem mudar o contrato visual. <!-- BAR-07 -->

#### B3: tasks mais ágeis e sem painel vazio (Should)

1. Sem seleção, a coluna direita mostra o resumo de conclusão quando há tarefas e todas estão concluídas (último gate R2, commits); senão, as fases com contagem; sem tarefas, o vazio de tasks. Os estados não se sobrepõem. <!-- TSK-01 -->
2. Com contêiner abaixo de 520 px, o gate segue visível como ícone de forma distinta com nome acessível; a palavra fica na dica e no detalhe. <!-- TSK-02 -->
3. A linha inteira de um gate falho expande, não só a seta, também pelo teclado. <!-- TSK-03 -->
4. "Ir para a próxima (Txx)" (R1) seleciona e rola até a tarefa; sem próxima, fica desabilitado com explicação. <!-- TSK-04 -->
5. Fase concluída começa recolhida (regra atual, com teste). <!-- TSK-05 -->
6. Estados carregando e erro das tasks e dos gates (UX-09). <!-- TSK-06 -->

Prioridade da pré-revisão do lote 1: a 960 px o chip da nota não pode espremer o título da tarefa; o título vem primeiro.

#### B4c: teclado nas tasks e folha de atalhos (Should)

1. Na lista de tarefas, ↑/↓ entre tarefas, Enter abre o detalhe e `n` vai à próxima pendente (R1). <!-- KTS-01 -->
2. Espaço no checkbox faz exatamente a operação explícita do clique, só com o opt-in do projeto ligado e o foco na tarefa, preservando os conflitos; com opt-in desligado, texto em edição ou modal aberto, o arquivo não muda (teste com hash; TEC-07b). <!-- KTS-02 -->
3. `?` fora de campo de texto, ou a paleta, abre a folha de atalhos por área, em PT e EN, com foco preso e Esc devolvendo o foco; folha e dicas saem do mesmo catálogo. <!-- KTS-03 -->
4. Atalhos do editor (CodeMirror) não são interceptados dentro dele. <!-- KTS-04 -->

#### B2: busca única na barra superior (Should)

1. A barra superior tem o campo "Buscar spec ou texto… Ctrl K", que abre a paleta; em largura estreita vira só o ícone, com `aria-label` e dica. <!-- FND-01 -->
2. A paleta mostra num só fluxo specs, comandos e, depois de `/` ou de N letras, trechos de conteúdo por spec; N fica no `design.md` e é testado em N−1, N e no prefixo; Ctrl+Shift+F continua abrindo a tela cheia. <!-- FND-02 -->
3. Em troca rápida de termo ou de projeto, só a consulta atual atualiza a lista (UX-09). <!-- FND-03 -->
4. Índice atualizando mostra "Índice atualizando…" com o que já tem; sem resultado, "Nada encontrado" com sugestão; erro, mensagem e "Tentar de novo". <!-- FND-04 -->
5. Enter num resultado revalida a origem (R4) e abre na cópia e na seção certas. <!-- FND-05 -->
6. A paleta só lê; nenhum comando novo escreve em spec. <!-- FND-06 -->

#### B4b: teclado na sidebar (Should)

1. Na lista, ↑/↓ entre specs, ←/→ recolhem e expandem o projeto, Enter abre, Home/End vão às pontas; um só item tabulável (roving); os atalhos atuam só no componente ativo. <!-- KSB-01 -->
2. Item focado removido pelo watcher: o foco vai ao próximo irmão visível ou, sem irmãos, ao controle da lista vazia. <!-- KSB-02 -->
3. Filtro ativo e lista vazia: "Nenhuma spec com esse filtro" com "Limpar filtro". <!-- KSB-03 -->
4. Foco visível, item atual anunciado (`aria-current`; nome com chave, título e estado) e rolado para dentro da vista. <!-- KSB-04 -->

#### C3: salvar repetido não sobrescreve edição externa (Should)

1. Primeira tentativa bloqueada, edição externa durante a espera e liberação: conflito, conteúdo externo preservado e texto local no editor. <!-- RTY-01 -->
2. Liberação sem edição externa: uma substituição completa e nenhum conflito. <!-- RTY-02 -->
3. Bloqueio persistente: a mensagem atual de "arquivo em uso" permanece. <!-- RTY-03 -->
4. A impressão digital é conferida imediatamente antes de cada tentativa em arquivo existente. <!-- RTY-04 -->
5. Teste determinístico nos dois sistemas; o caso Windows valida o bloqueio nativo. A pequena janela entre a última conferência e a substituição fica documentada. <!-- RTY-05 -->

#### C4b: interface para links externos (Should)

1. Link para fora mostra o vínculo (origem → destino) antes de ler os bytes; abrir para leitura exige escolha específica. <!-- SCU-01 -->
2. Editar exige escolha específica para o destino atual; destino mudado invalida a escolha (C4a-4). <!-- SCU-02 -->
3. No export, imagem com destino externo é omitida por padrão, com o motivo; o aviso lista o item. <!-- SCU-03 -->
4. Link quebrado tem mensagem própria, sem tocar o destino. <!-- SCU-04 -->
5. A mesma política no backend e na interface; testes com dados fictícios (interno, externo, quebrado). <!-- SCU-05 -->

#### B1: restante da revisão de layout (Must, guarda-chuva)

1. Cada achado da Iris tem destino explícito (tabela das stories, B1). <!-- LYT-01 -->
2. Item que bloqueia leitura ou corta conteúdo entra no lote 1 (B1.4 coberto pela B6b, B1.7 pela B7). <!-- LYT-02 -->
3. Cada item feito cumpre a DoD 2A e tem a evidência aprovada pela Iris. <!-- LYT-03 -->
4. Item que muda o guia atualiza `docs/design/` no mesmo commit. <!-- LYT-04 -->
5. Os critérios da B7 (zoom, foco, conteúdo não salvo) seguem preservados um a um. <!-- LYT-05 -->

Itens: B1.1 (RL-10) selects e checkboxes com os tokens do guia, foco visível e teclado nativo, nos dois temas; B1.2 (RL-12) a partir de 1908 px o conteúdo de tasks segue a largura máxima de leitura, centrado como nas outras abas; B1.3 (RL-14) a seta de expandir dos gates alinhada à grade da linha em toda largura e zoom; B1.5 (RL-16) cada contagem num só lugar, detalhes do watcher só sob demanda; B1.6 (RL-17) na paleta o título tem prioridade e o projeto trunca primeiro, com o nome completo na dica e no nome acessível. Mais as sugestões das pré-revisões listadas na T23.

#### B7 (parte): zoom do app (decisão do autor de 2026-12-10)

1. `Ctrl+=` (e `Ctrl++`), `Ctrl+-` e `Ctrl+0` aumentam, diminuem e voltam a 100%, por atalho próprio do app, sem `zoomHotkeysEnabled`. <!-- ZOM-01 -->
2. O zoom vai de 80% a 200%, em passos de 10%; nos limites, o atalho não faz nada. <!-- ZOM-02 -->
3. O valor fica em `navigation.json`, junto do `layout`, e volta na próxima abertura; um valor fora da faixa volta a 100%. <!-- ZOM-03 -->
4. Preferências tem o controle do zoom, operável pelo teclado. <!-- ZOM-04 -->
5. Mudar o zoom mostra um aviso breve na barra de status. **Mudança na v0.4.2 (SKI-47, LZO-06):** "Zoom N%" fica na barra de status enquanto o zoom for diferente de 100%; a 100% não aparece nada. <!-- ZOM-05 -->
6. Os limites L1 e L2 continuam lendo `window.innerWidth`, sem segunda divisão pelo zoom. <!-- ZOM-06 -->

#### A2b (parte): ações na fila (decisão do autor de 2026-12-11)

1. Cada linha ou card da fila tem "Marcar como visto": botão visível no hover e no foco da linha, e atalho na linha focada. Usa a mesma marca da A3b, com o mesmo desfazer, e a linha sai da fila na hora. <!-- QAC-01 -->
2. "Pular por agora" tira o item da fila até acontecer algo novo nele (novo sinal ou nova mudança) ou até o app reabrir; o critério exato fica no `design.md`. <!-- QAC-02 -->
3. Os itens pulados ficam no grupo recolhido "Pulados (N)", que expande e desfaz por item, como "Esperando outra coisa". <!-- QAC-03 -->
4. Gate falho e erro não podem ser marcados como vistos, porque não somem por terem sido vistos: para eles só existe "Pular", e a linha mostra por que a outra ação não está ali. <!-- QAC-04 -->
5. Dica do app, alvos mínimos da B6a, foco que vai para a linha seguinte depois da ação e anúncio em `aria-live`. <!-- QAC-05 -->
6. Os atalhos não colidem com os da fila, da B4 nem do zoom, e entram na folha de atalhos da B4c e no roteiro E2E. <!-- QAC-06 -->

### Lote 4

Os critérios de B5 (LED-01 a LED-06), A5 (CTX-01 a CTX-09) e C5 (ATM-01 a ATM-04) seguem a numeração das stories, na mesma ordem, e ganham o texto completo nesta spec quando o lote começar.

> Adiado para a v0.5 em 2026-12-11 (decisão do Alfred, pela pressa do autor em fechar a v0.4; o autor pode reverter). B5, A5 e C5 não entram na v0.4.0.

### Definition of Done

UX-01 a UX-13 e TEC-01 a TEC-10 das stories valem para toda story (a parte UX só para as que têm interface). A matriz de casos de cada story de interface fica em `.specs/features/quire-v0-4/evidencias/<Id>/`, só com dados sintéticos.

## Casos de borda

- Spec sem `summary.md`: bloqueio `desconhecido`, nunca "sem bloqueio".
- `Bloqueios: nenhum. <observação>`: sem bloqueio; a observação não vira bloqueio (visto na A1a).
- Várias notas na mesma tarefa, em grupos separados por `;`: a precedência decide a categoria.
- Mesmo commit em várias tarefas; tarefa com vários commits; commit rotulado por repositório (`repo a1b2c3d`).
- `gates.jsonl` com linha truncada no fim enquanto o agente escreve.
- Duas worktrees divergentes e uma terceira igual a uma delas.
- Link simbólico para fora da worktree, junção no Windows e link quebrado.
- Cache apagado com o app aberto; disco cheio durante a gravação do "visto".
- Janela de 960×600 com zoom de 150%.

## Rastreabilidade de requisitos

A tabela fica no `tasks.md` (UX-13), com cada critério apontando para um teste ou uma evidência da matriz.

## Critérios de sucesso

Os três níveis de §7.2 das stories: CI automático em Linux e Windows (inclusive o cenário integrado de triagem e a verificação de rede), teste manual dos três pacotes da mesma candidata e o aceite privado do autor depois de uma semana de uso real.
