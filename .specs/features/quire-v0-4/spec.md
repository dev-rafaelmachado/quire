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

Tudo o que a seção 8 das stories lista: A6 (resumo de diferenças por requisito, v0.5), CLI com JSON e MCP somente leitura (v0.5), revisão com comentários ancorados, preset Spec Kit, presets declarativos, vínculo entre specs de repositórios distintos, relatório de rastreabilidade para CI, kanban, Jira por API, tray e atalho global, vitrine open source e a "devolução ao agente". Nenhuma story escreve em pasta de spec além das gravações explícitas que já existem (editor e "Criar arquivo"), tratadas em C3 e C5.

## Premissas

- **P1:** a interface só mostra estado calculado no núcleo. Nenhuma tela tem regra própria para gate, próxima tarefa ou bloqueio (R1–R4 das stories).
- **P2:** a identidade de um item é projeto + spec + cópia (branch/worktree) + origem (R3). Chaves iguais em repositórios diferentes são projetos diferentes.
- **P3:** o estado do usuário (navegação e "visto") mora num armazenamento privado, fora de qualquer repositório, no mesmo diretório do índice (inclusive quando o índice tem caminho configurado). Apagar esse armazenamento não perde spec nem configuração.
- **P4 (E1, confirmada):** tarefa concluída sem commit registrado não gera sinal; fica "não verificável" no detalhe.
- **P5 (E2, confirmada):** `gates.jsonl` e `lessons.jsonl` ficam fora do "visto" (nem hash, nem texto).
- **P6:** dados reais da Exban só são lidos localmente na A1a. Só padrões generalizados (frases normalizadas, contagens, categorias) entram no repositório (TEC-08).

## Decisões do autor

- **A3 aceita** (2026-12-10): "visto" com impressão digital e a última versão vista no cache local descartável, com "Esquecer o que vi", "Marcar como não visto" e a primeira execução contando tudo como visto. Efeito: USR, SEEN, CHG.
- **B6 aceita com restrições:** `--err` só em falhas, com ícone e palavra, nunca nos diffs, matiz da Iris, guia atualizado na story. Efeito: ERR.
- **B6a Must, B6b Should no lote 1.**
- **E1 e E2 confirmadas** (P4, P5).
- **Pendente:** aprovação da convenção de estado (A1a) antes da A1b; aprovação dos orçamentos de desempenho (`design.md`, TEC-10) antes da A2a, A3c e A4.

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

1. QUANDO há uma fixture por preset (`generic` e `exban`) ENTÃO o teste DEVE fixar saídas independentes para nota da tarefa, bloqueio da spec e status do cabeçalho. <!-- STA-11 -->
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

### Lotes 3 e 4

Os critérios de A4 (BAR-01 a BAR-07), B3 (TSK-01 a TSK-06), B4b (KSB-01 a KSB-04), B4c (KTS-01 a KTS-04), B2 (FND-01 a FND-06), B1 (LYT-01 a LYT-05 e os itens B1.1 a B1.7), B5 (LED-01 a LED-06), C3 (RTY-01 a RTY-05), C4b (SCU-01 a SCU-05), A5 (CTX-01 a CTX-09) e C5 (ATM-01 a ATM-04) seguem a numeração das stories, na mesma ordem. Cada um ganha o texto completo nesta spec quando o lote começar, antes da primeira tarefa dele.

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
