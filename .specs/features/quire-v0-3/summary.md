# QUIRE v0.3 — Referências, lint, histórico e export

**Status:** Aprovada (decisões Q1–Q10 de 2026-11-16); **Bloco 1 (núcleo) concluído** em 2026-11-18, sem feedback de uso, por decisão do autor; Bloco 2 (interface) em execução · 1 de 8 fases completas · branch `feat/v0-3` · 16/28 tarefas
**Spec:** `spec.md` · **Design:** `design.md` · **Tarefas:** `tasks.md` · **Idioma:** pt-BR

## Em uma frase

Seguir um critério da spec até a tarefa, a evidência, o gate e o diff do commit sem sair do Quire, com backlinks pela gramática do preset, lint de estrutura no app e no CI (`quire lint`, com binário avulso para Linux), histórico git somente leitura, export HTML e PDF sem vazamento e criação de arquivo ausente, depois de fechar as dívidas de WSL, SmartScreen do MSI e fontes.

## Relatório do Bloco 1 (2026-11-18)

**O que está pronto** (branch `feat/v0-3`, sem push, 37 commits desde `a27f8d5`). Gate de fase verde no último commit de código (`edfb276`):
- fmt e clippy com `-D warnings`;
- 210 testes Rust, mais 4 ignorados de propósito (os de desempenho e o lint das próprias specs);
- typecheck e 206 testes vitest.

| Tarefa | Estado | Commit |
| --- | --- | --- |
| T2: SmartScreen documentado (DEB-12) | `[x]` | `be59b7f` |
| T3: Inter e JetBrains Mono embutidas (DEB-13) | gate passou, aguardando revisão visual | `77f3ff7` |
| T4: seção ativa do outline desde o primeiro render (DEB-14) | gate passou, aguardando revisão visual | `1861795` |
| T5–T8: spikes (referências, `git`, export, lint) | `[x]` | `43bcdae`, `f683f82`/`30cee06`, `5ff2f4c`, `e1f48d9` |
| T22, T25: fixtures (laboratório `acme_lab`, `STATE.md` com as três formas) | `[x]` | `0d56ecc`, `6e4bcea` |
| T9, T10, T26: referências (gramática, índice v3, cadeia até a evidência, `arquivo:linha`) | `[x]` | `16e9a55`, `92b8a4d`, `566c9ab` |
| T13, T27: lint (motor, regras, config; lint incremental no shell) | `[x]` | `a8ba2d2`, `6566923` |
| T16: histórico `git` somente leitura | `[x]` | `33b18ed` |
| T28: modelos e criação de arquivo ausente | `[x]` | `edfb276` |

**Comandos novos no shell:**
- Referências: `references_at`, `referenced_by`, `evidence_chain`, `locate_file_line` e `open_in_default_app`.
- Lint: `lint_spec` e `lint_summary`, mais o evento `lint://changed`.
- Histórico: `history_log`, `history_file`, `history_changes`, `history_commit` e `history_cancel`.
- Criação: `create_spec_file`; o `SpecDetail` ganhou `missingFiles`.

Bindings regenerados. Nenhuma interface nova: é tudo para o Bloco 2.

**Decisões dos spikes, com números:**
- **T5, referências:** consultas com p95 ≤ 0,10 ms e reindexação de um arquivo com p95 de 5 ms. O tamanho ficou em 0,54× o texto. Você aprovou o TD-39 (tokens de texto corrido classificados na consulta) e o teto de 0,6×. No índice real: 300 specs em 335 ms e "Referenciado em" com p95 de 13 ms.
- **T6, `git`:**
  - Com 50 mil commits, a primeira página do log leva p95 de 85 ms. Com 200 mil commits e a pasta mudando em 1 de cada 2.000, sem commit-graph, leva 858 ms. Com commit-graph, ≤ 68 ms.
  - Um arquivo num commit leva 1,6 ms.
  - O `.git` ficou byte a byte igual. O tempo limite de 5 s está mantido.
- **T7, export (só WebKitGTK):**
  - HTML: 0,9 s a frio e 0,2–0,3 s depois, com 258 KB. O Mermaid usa `htmlLabels: false`.
  - PDF: 26 páginas, 1,06 MB e ~100 ms, com as fontes do app incorporadas.
  - O WebKit ignora `break-after: avoid`, então cada título vai agrupado com o bloco seguinte. Não há número de página.
  - A impressão no app vai por um contêiner no próprio webview e o `print()` do Tauri.
- **T8, lint:** uma spec leva p95 de 0,5 ms e 300 specs levam 140 ms. No app, as 15 cópias das fixtures levam 29 ms, e o evento chega 75 ms depois da mudança.

**O que parou e por quê:**
- A parada da T5 (spike que contradizia a LNT-02) foi resolvida com a sua decisão.
- Nenhum gate falhou duas vezes pelo mesmo motivo. As falhas foram duas, e cada uma está no Journal:
  - o `cargo fmt` do spike T6, que passou por um erro de script meu (pipe que engolia o código de saída);
  - um teste intermitente de ETXTBSY na T28.
- Nenhum TD antigo mudou; os novos são o TD-39 e os complementos registrados no Journal.

**Decidido na implementação, dentro do design** (detalhes no Journal):
- `arquivo:linha` é lido também dentro de código inline. A extensão começa por letra, para `4.5:1` não virar arquivo. A busca vai da raiz e, se o arquivo não existir lá, da pasta da spec (o `spec.md:233` do `spec-format.md`).
- No `STATE.md`, a definição exige o ID no começo do título, do item de lista ou da primeira célula.
- O documento deduplicado do índice usa como chave papel + gramática + conteúdo.
- O `criterion-without-task` só dispara quando a spec rastreia requisitos em alguma tarefa.
- O evento de lint leva a lista de cópias (`instanceIds`).
- As fixtures da v0.3 ficam num terceiro repositório, `acme_lab`, num segundo caminho de varredura, para não mudar os testes da v0.1 e da v0.2.

**Lint das próprias specs do Quire:** a v0.1 tem 1 aviso, a v0.2 tem 2 e a v0.3 tem 7, todos `broken-reference` que de fato não resolvem. Nenhum erro.

**NÃO VERIFICADO:**
- Textos exatos do SmartScreen (T2).
- Fontes e PDF no WebView2 (T3, T7).
- O diálogo de impressão aberto pela janela real (T7).
- Disco frio no `git` e no lint (T6, T8).
- `git` antigo.
- O watcher ignora `.specs/STATE.md`: uma mudança só nele entra na próxima reconciliação (T10, a decidir no Bloco 2).

**Só o CI do Windows confirma:**
- os testes de referências, lint e histórico no NTFS: caminhos `C:\`, `file:///C:/` no clone raso, a normalização de `\`;
- a configuração hostil do `git` sem o passo de controle (os scripts `.sh` como hook);
- os tempos do lint e do índice.

O teste do "git" lento é só Unix.

**Ficou para o Bloco 2:** T11 → T12 → T14 → T15 → T24 → T17 → T18 → T19 → T20 → T21 → T23. A T11 é a primeira tarefa de interface.

**Depende de você:**
1. Revisar as capturas da T3 e da T4 em `/tmp/quire-shots/v0-3/` (refeitas em 2026-11-18, nos dois temas e com o fontconfig vazio).
2. Fazer o push da `feat/v0-3` para o CI do Windows.
3. A T1, as rodadas no WSL.
4. O bloco "Feedback de uso", quando houver.

## Feedback de uso

**Feedback de uso: ok, sem mudança de escopo** (autor, 2026-11-18, ao revisar o Bloco 1). A execução do Bloco 1 tinha começado antes, por decisão do autor (2026-11-16, risco aceito); com este retorno, o Bloco 2 segue sem mudar a spec. Os campos abaixo ficam para o uso da v0.3.

- **Período e ambiente de uso** (sistema, quantos projetos e specs, com ou sem agente escrevendo junto):
- **O que mais atrapalhou:**
- **O que faltou para seguir um critério até a evidência:**
- **Bugs encontrados:**
- **Efeito na ordem das fases ou no escopo da v0.3:**

## Fases

<!-- progress:start -->
| Fase | Repositório | Tarefas |
|---|---|---|
| 0: Dívidas da v0.2 | quire | 3/4 |
| 1: Spikes | quire | 4/4 |
| 2: Referências e navegação | quire | 5/7 |
| 3: Lint | quire | 2/5 |
| 4: Histórico e diff via git | quire | 1/3 |
| 5: Export | quire | 0/2 |
| 6: Criar arquivo ausente | quire | 1/2 |
| 7: Fechamento da v0.3 | quire | 0/1 |

**Total:** 16/28 tarefas
<!-- progress:end -->

## Onde parou

- **Fase / tarefa:** Bloco 2 em execução (T11)
- **Concluídas (`[x]`):** T2, T3, T4, T5, T6, T7, T8, T22, T25, T9, T10, T26, T13, T27, T16, T28
- **Em andamento:** nenhuma
- **Aguardando o autor:** T1 (rodadas no WSL); push para o CI do Windows
- **Próximo passo:** T15 (`quire lint` no CLI)
- **Pré-requisitos vindos da v0.2:** nenhum bloqueante; a v0.3 segue em paralelo (Q9). Ficam na v0.2: revisões visuais, roteiro E2E, roteiro de teclas mortas e IME, `quire .` no Windows, orçamento de memória da T6 e a decisão de publicar a `v0.2.0-rc.1` ou fechar a `v0.2.0`
- **Bloqueios:** nenhum. A T1 (WSL) continua com o autor e não bloqueia (Q7)
- **Arquivos sem commit:** nenhum
- **Branch / worktree:** `feat/v0-3`, criada de `main` em `a27f8d5`; sem push, sem PR, sem tag

## Pendências da v0.2 e destino na v0.3

Levantadas no Relatório da manhã, na tabela de pendências, no "Onde parou" e no Journal da v0.2 (`.specs/features/quire-v0-2/summary.md`):

| Pendência | Origem | Destino |
| --- | --- | --- |
| Rodadas no WSL (spikes T2 e T3 da v0.1) e remoção de `apps/desktop/src/spike/` | T8 da v0.2 (bloqueada sem WSL) | **T1** (DEB-11), Fase 0, do autor; não bloqueia (Q7) |
| Escrita em `\\wsl$`, DrvFs e 9p (P6 da v0.2; `VERIFIED_ATOMIC` vazia) | T11 da v0.2 | **T1**: a decisão sai do dado; sem dado, as classes seguem somente leitura (TD-22) |
| MSI sem assinatura (aviso do SmartScreen) | release `v0.2.0-rc.1` | **T2** (DEB-12): não assinar e documentar o SmartScreen (Q6, TD-37) |
| Fontes Inter e JetBrains Mono não embutidas | T14 da v0.1, adiada na v0.2 | **T3** (DEB-13): agora é necessária, porque o PDF precisa sair igual no WebKitGTK e no WebView2 (EXP-06) |
| Seção ativa do outline só depois de rolar até um título | T16 da v0.1, adiada na v0.2 (cosmético) | **T4** (DEB-14): o voltar/avançar restaura a rolagem e precisa do destaque correto |
| `arquivo:linha` e IDs clicáveis | T18 e T19 da v0.1 | **T11, T12** (REF-04, REF-09) |
| Abrir no `$EDITOR` na linha | T18 e T19 da v0.1 | **Backlog** (Should fora do fatiamento); a v0.3 abre no aplicativo padrão e copia `caminho:linha` |
| "Comparar selecionadas" no seletor de instâncias | T20 da v0.1, wireframe 4 | **T18** (HIS-07) |
| "N commits à frente" no seletor | T20 da v0.1 | **Backlog**: não serve ao critério de pronto da v0.3 |
| Detecção de unidade de rede mapeada no Windows | T21 da v0.1, adiada na v0.2 | **Descartada da v0.3**: exige FFI ou dependência com `unsafe` encapsulado (o motivo que descartou a opção (b) do TD-20); `[watch.paths]` cobre. Reavaliar só com feedback de uso no Windows |
| Criar spec ou arquivo novo (P1 da v0.2) | backlog decidido na v0.2 | **T21** (NEW) para arquivo primário ausente; spec nova na v0.4 (Q4) |
| Alerta `tasks.md` × tabela do `summary.md` (P5 da v0.2, PRG-02 reservado) | backlog decidido na v0.2 | **T13**: regra `progress-mismatch`, com o ID PRG-02 reservado |
| `parse::summary_progress` sem uso | design da v0.2 | **T13** |
| Revisões visuais T3, T16–T20, T22–T24 e E2E T26 da v0.2 | Relatório da manhã da v0.2 | **Continuam na v0.2**, sem bloquear (Q9) |
| Teclas mortas e IME no Wayland (T9); `quire .` sem prender o terminal no Windows (T5) | Onde parou da v0.2 | **Continuam na v0.2** (manual, do autor) |
| Orçamento de memória do modo Dividir (≤ 456 MB) | T6 da v0.2 | **Continua na v0.2**, aguardando o autor (Q9) |
| Publicar a `v0.2.0-rc.1` ou fechar a `v0.2.0` | release de teste de 2026-11-16 | **Autor** (Q9) |
| `tauri-specta` e `specta` em rc | DEB-08 da v0.2 | **T23**: nova verificação, como na T7 da v0.2 |
| ACLs do Windows no rename (TD-12) | "Não verificado" do design da v0.2 | **Continua risco**, sem tarefa: nenhum critério da v0.3 depende disso, e o CI não mostra problema |
| Revisões visuais e tag `v0.1.0` da v0.1 | v0.1 | **Continuam na v0.1** |

## Backlog da v0.4 decidido na v0.3

- Criar spec nova, com pasta, chave, slug, repositório e worktree (Q4)
- Binário avulso do `quire-cli` para outras arquiteturas e sistemas (aarch64, macOS)
- Abrir `arquivo:linha` no `$EDITOR` na linha; "N commits à frente/atrás"; detecção de unidade mapeada no Windows
- Correção automática pelo lint
- Should restantes do MoSCoW: journal com quick-add, copiar contexto para um agente, indicadores de git por projeto

Decididos como **não** (sem backlog): forma qualificada de ID entre specs (Q1), supressão do lint dentro do arquivo (Q2), export de `gates.jsonl` e `lessons.jsonl` (Q5) e assinatura do MSI enquanto o público for o time (Q6, TD-37).

## Medições

Ainda nenhuma. Cada spike e a T1 preenchem a sua seção.

### T1: rodadas no WSL (DEB-11)

Mesma tabela da T11 da v0.2. As linhas de btrfs, tmpfs, ext4 e NTFS já estão medidas lá.

| Sistema de arquivos | Onde | Leituras concorrentes / ruins | Modo depois do rename | Alvo somente leitura | Link simbólico | Arquivo aberto | Eventos |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DrvFs (`/mnt/c` no WSL) | máquina do autor | **NÃO VERIFICADO** | | | | | |
| 9p (WSL ↔ Windows) | máquina do autor | **NÃO VERIFICADO** | | | | | |
| `\\wsl$` / `\\wsl.localhost` (Windows → WSL) | Windows com WSL | **NÃO VERIFICADO** | | | | | |

### T5: índice de referências (REF-10)

**Como:** `cargo run --release -p quire-core --example refs_spike` (SQLite embutido do `rusqlite` 0.42, banco em memória, `VACUUM` antes de medir o tamanho, `dbstat` para as tabelas). Corpus sintético: 10 projetos × 30 specs × 7 arquivos, mais um `STATE.md` por projeto com 30 `AD-xxx` (um terço em título, um terço em item de lista, um terço em linha de tabela), **5,8 MB de texto**. Prefixos de ID sorteados de uma lista de 40, então o mesmo ID aparece em várias specs. O texto corrido cita IDs da própria spec, chaves de outras specs, `AD-xxx`, `arquivo:linha` em código inline, links relativos e tokens com forma de ID que não são requisito (`TD-NN`). Densidade maior que a de uma spec real, de propósito. 30 repetições por consulta.

| Medida | Gramática do design (requisito e chave gravados à parte) | Um registro por token, classificado na consulta (proposta) |
| --- | --- | --- |
| Extração (2.110 arquivos) | 60 ms, 82.789 ocorrências (39 por arquivo) | 49 ms, 55.200 ocorrências (26 por arquivo) |
| Índice completo sem referências (FTS da v0.2) | 179 ms, 9,9 MB | igual |
| Índice completo com referências | 339 ms (+160 ms), 14,4 MB | 303 ms (+124 ms), 13,0 MB |
| Tabelas e índices de referência (`dbstat`) | 4,5 MB = **0,78×** o texto | 3,1 MB = **0,54×** o texto |
| Reindexar 1 arquivo (FTS + referências) | p50 4,44 ms, p95 4,99 ms | p50 4,15 ms, p95 4,51 ms |
| "Referenciado em" de um ID na própria spec | p50 0,02 ms, p95 0,04 ms | p50 0,02 ms, p95 0,03 ms |
| Uma chave de issue no workspace (com o projeto) | p50 0,02 ms, p95 0,03 ms | igual |
| Um `AD-xxx` no projeto (definição e usos) | p50 0,05 ms, p95 0,10 ms | p50 0,05 ms, p95 0,08 ms |
| Usos com forma de requisito que a spec não define | 5.604 de 23.089 | 0 de 11.700 |

Tirar a coluna `col` não muda o tamanho (0,53×). Consultas e reindexação ficam muito abaixo do orçamento de REF-10 (p95 ≤ 50 ms e ≤ 10 ms). O tamanho passa do teto de 0,5× nas duas variantes, mas dentro do limite de 2× que pararia a execução por si só.

**Varredura das specs reais do Quire e das fixtures** (`refs_spike -- scan`, só leitura). Tokens com forma de ID de requisito que a própria spec não define:

| Spec | IDs definidos | Usos com forma de ID | Não definidos na spec | Desses, em `**Requirement**` ou na tabela do `validation.md` | Mais frequentes |
| --- | --- | --- | --- | --- | --- |
| `quire-v0-1` | 47 | 187 | 23 | 0 | `TD-05`, `TD-03`, `TD-07` |
| `quire-v0-2` | 64 | 444 | 123 | 0 | `PRG-02`, `TD-12`, `TD-22`, `TD-14` |
| `quire-v0-3` | 49 | 452 | 145 | 0 | `TD-22`, `TD-31`, `TD-37`, `TD-38` |
| fixture `bill-31-invoice-export` | 2 | 11 | 9 | 0 | `BILL-31` (a chave de issue da própria spec) |
| fixture `acme-142-service-tokens` | 4 | 20 | 1 | 0 | `TD-01` |

**Decisão (autor, 2026-11-17):** a proposta do spike. Tokens de texto corrido são gravados uma vez e classificados na consulta; os usos estruturados continuam estritos (TD-39, A2, REF-08, LNT-02). O orçamento de tamanho da REF-10 passa a **≤ 0,6×** o texto. A variante proposta é a do esquema real: `kind` 1 passa a ser "token de texto corrido", e as tabelas `refs` reaproveitam o `fts_docs`/`file_docs` do FTS (um documento pode não ter linhas de FTS, como o `lessons.jsonl`), sem uma segunda tabela de hashes.

### T6: `git` em repositório grande (HIS-08)

**Como:** `cargo run --release -p quire-core --example history_spike -- <commits> <arquivos> <a cada N>`. O exemplo gera um repositório sintético com `git fast-import` numa pasta temporária, faz `gc --aggressive` e mede cada chamada 20 vezes, com o endurecimento do TD-31: `--no-pager`, `core.fsmonitor=false`, `core.untrackedCache=false`, `diff.external=`, `color.ui=false`, `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`, `GIT_PAGER=cat`, `GIT_EDITOR=true`, `GIT_ASKPASS=` e `LC_ALL=C`. Roda duas vezes: sem commit-graph (pior caso) e com `commit-graph --changed-paths` escrito pelo spike na própria cópia. `git` 2.56.1, i5-1235U, repositório em tmpfs (page cache quente).

| Chamada | 50 mil commits, 20 mil arquivos, pasta em 1/200 (44 MiB) — sem / com commit-graph | 200 mil commits, 50 mil arquivos, pasta em 1/2.000 — sem / com commit-graph |
| --- | --- | --- |
| `log -n 50 -- <pasta>` (1ª página) | p50 50 / 11 ms, **p95 85 / 13 ms** | p50 486 / 65 ms, **p95 858 / 68 ms** |
| `log -n 50 --skip=200 -- <pasta>` | p95 240 / 36 ms | p95 2.708 / 143 ms (passa do fim: percorre todo o histórico) |
| `show <commit>:<spec.md>` | **p95 1,5 / 1,6 ms** | p95 1,6 / 1,5 ms |
| `cat-file --batch`, 7 arquivos | p95 1,5 / 1,6 ms | p95 1,7 / 1,7 ms |
| `diff-tree -r --name-status -z` de um commit | p95 3,5 / 4,0 ms | p95 5,7 / 5,7 ms |
| `diff --name-status` entre dois commits, só a pasta | p95 1,5 / 2,0 ms | p95 1,7 / 1,9 ms |
| `rev-parse --verify <curto>^{commit}` | p95 1,3 / 1,5 ms | p95 1,3 / 1,5 ms |
| `.git` byte a byte igual depois de tudo | **sim** (28 arquivos) | **sim** |

Num clone raso (`--depth 1`), o log da pasta lista 1 commit, e `rev-parse --is-shallow-repository` diz `true`: é o sinal para o aviso "histórico truncado".

**Decisão:** o orçamento da HIS-08 está confirmado (1ª página p95 ≤ 1 s mesmo no pior caso medido, sem commit-graph; arquivo num commit p95 ≤ 300 ms com folga de 200×). O **tempo limite fica em 5 s por chamada** (o padrão da v0.1): só a caminhada até o fim de um histórico de 200 mil commits sem commit-graph chegou a 2,7 s. Num repositório maior, o `log` é encerrado no limite e a UI mostra o que já tinha chegado. Por isso o `history` lê a saída do `log` em fluxo e guarda o que recebeu antes de encerrar o processo (HIS-06). A paginação usa `--skip`. As opções `core.fsmonitor=false` e `diff.external=` passaram pelo `git` 2.56.1 sem erro. O `core.fsmonitor=` vazio, previsto no design, foi trocado por `false`, que é inequívoco. **NÃO VERIFICADO:** disco frio (limpar o cache do SO exige root; o repositório ficou em tmpfs) e versões antigas do `git` (CI: Ubuntu e Windows têm as delas).

### T7: export, PDF e Mermaid em SVG (EXP-05, EXP-06, EXP-07)

**Como:** projeto Vite isolado `apps/desktop/src/spike-export/`.
- **Página:** gera o HTML do export a partir da mesma árvore do modo Ler (`toHast`), com Shiki em estilos embutidos (`github-light`), Mermaid como SVG embutido (tema `default`, `securityLevel: "strict"`, dagre), `hast-util-to-html` e uma folha CSS fixa com regras `@media print`.
- **Documento:** a spec sintética de 40 KB do spike da v0.1 (6 diagramas válidos e 1 inválido de propósito).
- **Impressão:** `print.py` usa o **mesmo WebKitGTK 2.54.2 do app** via PyGObject, na saída headless do Hyprland. Ele carrega a página e imprime cada HTML para PDF com uma `WebKit2.PrintOperation`, sem diálogo (impressora "Print to File", A4). Tudo é gravado numa pasta temporária.

| Medida (WebKitGTK, Linux) | Resultado |
| --- | --- |
| Gerar o HTML, primeira vez (inclui carregar Shiki e Mermaid) | 856 ms (parse 81, realce 301, Mermaid 460, serialização 8) |
| Gerar o HTML, depois | 198 a 288 ms (Mermaid 145 a 214 ms) |
| Tamanho do HTML | 258 KB (40 KB de markdown); 0 `<script>`, 0 `src`/`href` remoto |
| Mermaid com `htmlLabels: false` × padrão | 0 × 66 `foreignObject`; mesmo layout dos nós, só a quebra de linha dentro de uma caixa muda (páginas 3, 6 e 10 comparadas) |
| PDF (A4) | 26 páginas, 1,06 MB, ~100 ms por impressão; produtor Skia/PDF |
| Fontes no PDF | com `@font-face` das fontes do app: Inter e JetBrains Mono incorporadas; sem: Adwaita Sans do sistema. Os rótulos do Mermaid saem em Liberation Sans (fonte padrão do Mermaid) |
| `break-inside: avoid` em tabelas, código e diagramas | **respeitado**: nenhum desses elementos partido |
| `break-after: avoid` nos títulos | **ignorado**: 5 títulos órfãos no pé da página ("2.4 Diagrama", "3.4 Diagrama", "5.1 Tabela…") |
| Título agrupado com o bloco seguinte em `div.keep` com `break-inside: avoid` | **nenhum título órfão**; 28 páginas em vez de 26 |
| Número de página | indisponível: o WebKit não implementa as margens de `@page` (`@bottom-right`), e a impressão sem diálogo não tem opção para isso |

**Mecanismo de impressão no app** (lido no código do `wry` 0.57.2, usado pelo Tauri 2.12):
- No Linux, `WebviewWindow::print()` cria uma `webkit2gtk::PrintOperation` e chama `run_dialog`, o diálogo do GTK.
- No Windows, `print()` faz `eval("window.print()")`.
- Nos dois casos sai a página inteira do webview.

**Decisão:**
1. **HTML:** confirmado como no TD-33, dentro de EXP-07 com folga: 0,9 s a frio, 258 KB. O Mermaid do export usa `htmlLabels: false`. A T19 também passa `themeVariables.fontFamily` com a pilha da UI, para os rótulos dos diagramas usarem a mesma fonte; isso não foi medido.
2. **PDF:** um **contêiner de impressão no próprio webview**, com `@media print` escondendo o resto do app, impresso pelo `print()` do Tauri. Esse caminho tem código conhecido nos dois sistemas, as fontes embutidas do app valem sem nada a mais (EXP-06), e não exige uma segunda janela carregando os recursos.
3. **Quebras de página:** cada título vai agrupado com o bloco seguinte, porque o WebKit ignora `break-after: avoid`.
4. **Número de página:** o PDF não tem; documentado na T20.
5. **PDF no Linux:** disponível.

**NÃO VERIFICADO:**
- Todo o WebView2: quebras, fontes e o diálogo "Salvar como PDF".
- O fluxo do diálogo do GTK aberto pelo `print()` do Tauri na janela real, que exige clique humano.
- A pilha de fontes nos rótulos do Mermaid.

### T8: lint incremental (LNT-08)

**Como:** `cargo run --release -p quire-core --example lint_spike`. O exemplo grava num tempdir 10 repositórios com 30 specs cada (7 arquivos por spec, `STATE.md` e 30 arquivos de código por repositório) e roda um protótipo das regras da LNT-02, já com a decisão da T5 (usos estruturados estritos). O protótipo lê tudo do disco e usa os parsers reais (`parse::ids`, `parse::tasks`, `parse::summary_progress`), como o `quire lint` e o app farão, sem índice. Os defeitos estão plantados (requisito ausente, dependência inexistente, progresso divergente, `AD-xxx` sem definição, `arquivo:linha` além do fim, critério sem evidência).

| Medida | tmpfs | disco (btrfs, cache quente) |
| --- | --- | --- |
| Primeira spec (regexes compiladas, `STATE.md` lido) | 1,90 ms | 2,10 ms |
| Uma spec, quente | p50 0,45 ms, **p95 0,50 ms** | p50 0,54 ms, **p95 0,86 ms** |
| 300 specs em sequência | **140 ms** | 145 ms |
| 300 specs em 12 threads | 41 ms | 37 ms |
| Memória de pico | +6 MB (3 → 9 MB) | igual |

**Decisão:**
- O orçamento da LNT-08 está confirmado com folga de 60× por spec e de 14× para o workspace.
- **Na abertura**, o lint roda inteiro, em sequência, numa thread de fundo, depois da primeira varredura. Não precisa de paralelismo nem de lint só sob demanda.
- **Na reconciliação**, o lint refaz só a spec afetada.
- Os `arquivo:linha` contam as linhas do arquivo de destino uma vez por spec. Os `STATE.md` são lidos uma vez por repositório em cada passada.

**NÃO VERIFICADO:** disco frio.

## Journal

- 2026-11-16 · planejamento · branch `docs/v0-3-spec` criada de `main` (`13523e6`, depois do merge da v0.2 em `5efaa19` e do registro da release de teste `v0.2.0-rc.1`). Fontes lidas: `AGENTS.md`, `docs/ideation/moscow.md` (fatiamento v0.3+ e critério de pronto), `docs/spec-format.md`, spec, design, tasks e summary da v0.1 e da v0.2 (Relatório da manhã, pendências, "Onde parou", medições T6, T9, T10 e T11), e o código atual (`parse/ids.rs`, `parse/tasks.rs`, `parse/summary.rs`, `preset.rs`, `config.rs`, `git.rs`, `index.rs`, `write.rs`, `lib/markdown/`, `features/conflict/diff.ts`, `src-tauri/Cargo.toml`, `quire-cli`)
- 2026-11-16 · planejamento · **a spec nasce sem feedback de uso da v0.2.** O campo de feedback do pedido veio vazio, e a v0.2 virou release de teste no mesmo dia. Registrado como risco no design e como Q10
- 2026-11-16 · planejamento · achado que muda o desenho dos backlinks: **IDs de requisito são únicos só dentro da spec**: o `spec-format.md` define o padrão do ID, mas nada impede duas specs do mesmo projeto de usarem o mesmo (A1). Hoje não há colisão nas specs do Quire (a v0.2 continuou a numeração da v0.1) nem nas fixtures (`TOK`, `RTL`, `INV`), conferido por comparação dos IDs; a T22 planta uma colisão para testar. Por isso um ID nu resolve só na própria spec (TD-26), e a ligação entre specs é pela chave de issue. A forma qualificada (`ACME-142/CCR-03`) muda o formato e ficou como Q1. Os IDs novos desta spec evitam colisão com os da v0.2: DEB e OSS continuam a numeração (DEB-11 a DEB-14, OSS-07, OSS-08), e o alerta `tasks.md` × `summary.md` usa o PRG-02 reservado na v0.2
- 2026-11-16 · planejamento · decisões de desenho registradas como TD novos sem reescrever os antigos: TD-25 a TD-36, mais o TD-37 reservado para a assinatura do MSI. O TD-30 complementa o TD-20: o `quire-cli` deixa de ser só um repassador do Windows e passa a depender do `quire-core` para executar o `quire lint` no console, porque o binário GUI do Linux depende do WebKitGTK e não serve a um CI. Publicar o `quire-cli` para Linux ficou como Q3
- 2026-11-16 · planejamento · confirmado no código: o modo Ler não renderiza HTML cru (sem `rehype-raw`), o Mermaid roda com `securityLevel: "strict"`, links não `http(s)` não navegam, não há `tauri-plugin-dialog`, e o `git.rs` já tem tempo limite (5 s) e trata o `git` ausente. Com isso, o export reaproveita a árvore do modo Ler sem precisar sanitizar HTML do usuário, e o histórico parte do mesmo mecanismo de processo do `git` da v0.1
- 2026-11-16 · planejamento · riscos tratados de frente no design: IDs ambíguos (TD-26), falsos positivos do lint (pré-condições por regra, fixtures limpas com zero problemas, severidade conservadora), `git` lento ou ausente (tempo limite, cancelamento, paginação), `git` executando código do repositório por `core.fsmonitor`/`diff.external`/`textconv` (TD-31, com teste de arquivo-sentinela), export vazando caminho (teste de vazamento, verificação antes de gravar, JSONL fora), PDF diferente entre WebKitGTK e WebView2 (fontes embutidas, spike T7) e desempenho do índice de referências (spike T5)
- 2026-11-16 · planejamento · Fase 0 decidida: T1 (WSL, do autor, não bloqueia pelo padrão da Q7), T2 (assinatura do MSI), T3 (fontes, agora exigidas pelo PDF) e T4 (outline, exigido pelo voltar/avançar). Detecção de unidade mapeada no Windows descartada da v0.3, com justificativa na tabela de pendências
- 2026-11-16 · planejamento · **decisões do autor sobre Q1–Q10 registradas; spec aprovada.** Q1: sem ID qualificado entre specs. Q2: silenciar o lint só por configuração. Q3: publicar o `quire-cli` para Linux na release (história nova PKG-01 a PKG-03, TD-38 e T24; o `release.yml` muda na T24, não agora). Q4: criar spec nova na v0.4. Q5: sem export de JSONL. Q6: MSI sem assinatura, SmartScreen documentado (TD-37; a T2 vira documentação). Q7: a rodada no WSL não bloqueia. Q8: `AD-xxx` definido em título, começo de item de lista ou primeira célula de tabela (REF-11; T25 com um `STATE.md` sintético nos três casos). Q9: em paralelo com a v0.2, a partir da `main` atualizada. Q10: aprovada, mas a execução só começa depois do uso real da `v0.2.0-rc.1`; o bloco "Feedback de uso" fica aberto acima
- 2026-11-16 · planejamento · achado ao desenhar a T24: no Linux, `app_path` do `quire-cli` procura um `quire` ao lado do executável (`crates/quire-cli/src/lib.rs`). No `.tar.gz`, o próprio auxiliar se chama `quire`, então ele se acharia como app e se lançaria de novo, em laço. O design e a T24 passam a exigir que `app_path` recuse o próprio executável
- 2026-11-16 · autor · **decisão do autor: executar a v0.3 sem feedback de uso da `v0.2.0-rc.1`.** O bloco "Feedback de uso" continua vazio, e a regra da Q10 (feedback que mude o escopo volta para a spec antes da T1) fica suspensa para o Bloco 1. **Risco aceito pelo autor:** o escopo da v0.3 pode atacar uma dor que o uso real não confirmaria; se o feedback chegar durante a execução e mudar o escopo, a execução para e a spec é revista
- 2026-11-16 · planejamento · **Bloco 1 definido pelo autor:** Fase 0, spikes e as tarefas de núcleo sem interface (índice de referências, motor e regras de lint, histórico git somente leitura, criação de arquivo ausente no núcleo e os comandos e eventos do shell). A primeira tarefa de interface na ordem do `tasks.md` é a **T11**. Como as tarefas de núcleo das Fases 3, 4 e 6 vinham depois de tarefas de interface na ordem linear, e três tarefas misturavam as duas camadas, o `tasks.md` ganhou a seção "Blocos de execução": o núcleo da T12 virou a **T26** (`evidence_chain` e comandos de `arquivo:linha`), o da T14 virou a **T27** (comandos `lint_spec`/`lint_summary` e evento `LintChanged`) e o da T21 virou a **T28** (modelos e `create_spec_file`). Rastreabilidade ajustada (REF-06, REF-09, LNT-05, LNT-08, NEW-02, NEW-03) e checagem de consistência limpa: 49 IDs, 28 tarefas. Ordem do Bloco 1: T2 → T3 → T4 → T5 → T6 → T7 → T8 → T22 → T25 → T9 → T10 → T26 → T13 → T27 → T16 → T28; T1 pendente com o autor. Bloco 2: T11 → T12 → T14 → T15 → T24 → T17 → T18 → T19 → T20 → T21 → T23. Branch `feat/v0-3` criada de `main` em `a27f8d5` (merge do PR #3 com a spec)
- 2026-11-16 · T2 · MSI sem assinatura: SmartScreen documentado (be59b7f); gate verde. README (seção Windows) com o aviso em inglês e os textos em português entre parênteses ("O Windows protegeu o computador", "Mais informações", "Executar assim mesmo"), o aviso possível do navegador no download e a orientação de só fazer isso com o MSI da página de releases; passo 75 no `docs/e2e.md` (seção nova da v0.3). TD-37 conferido no design, com a condição para reavaliar. `release.yml` e `ci.yml` intocados. **NÃO VERIFICADO:** os textos exatos do SmartScreen para um `.msi` (vêm da documentação e do comportamento conhecido do Windows; sem Windows aqui)
- 2026-11-16 · T3 · fontes embutidas (77f3ff7); gate verde, **aguardando revisão visual**. Inter e JetBrains Mono do Fontsource 5.3.0 (`@fontsource-variable`, só baixados com `npm pack` para copiar os arquivos; nenhuma dependência nova no `package.json`), em woff2 variável (pesos 100–900 e 100–800), subconjuntos Latin e Latin Extended com os `unicode-range` do pacote, só a versão normal: o itálico do markdown é sintetizado pelo WebKit (o par itálico custaria mais 200 KB). Licenças OFL ao lado dos arquivos (`apps/desktop/src/assets/fonts/OFL-*.txt`); `@font-face` em `src/ui/fonts.css`, importado pelo `index.css` depois dos tokens, que não mudaram (o teste de cópia exata continua valendo). **Bundle:** `dist` de 7.689.761 para 7.880.011 bytes, **+190 KB** (orçamento ≤ 400 KB). Teste novo: só `url()` locais que existem, nenhum `http`/`@import`, as famílias dos tokens, licenças presentes. A CSP já tinha `font-src 'self' data:`, sem mudança. **Verificação sem fontes do sistema:** com `FONTCONFIG_FILE` apontando para um fontconfig vazio (`fc-list` = 0), o app em dev renderiza todo o texto em Inter e JetBrains Mono (`/tmp/quire-shots/v0-3/T3-fonts-no-system-fonts-dark.png`); só o ⭐ dos títulos vira caixa, porque emoji não está nos subconjuntos e não havia fonte de emoji. Capturas normais: `T3-fonts-{dark,light}.png`. Antes, esta máquina não tinha nenhuma família chamada `Inter` nem `JetBrains Mono` (só as Nerd Fonts), então a UI caía no `system-ui`. **NÃO VERIFICADO:** WebView2 (Windows) e a impressão com as fontes (vai para o spike T7)
- 2026-11-16 · T4 · seção ativa do outline desde o primeiro render (1861795); gate verde, **aguardando revisão visual**. Causa: o cálculo pegava o último `.md-heading` que passou do topo da área de rolagem; no topo do arquivo nenhum h2 tinha passado (nada destacado), o h1 (fora do outline) podia vencer, e um título dentro de seção recolhida tem `top` 0 e "passava" sempre. Agora `pickActive` (`features/spec-view/activeSection.ts`) considera só títulos do outline e visíveis (com caixa de layout), e sem nenhum que tenha passado escolhe o primeiro visível; o hook `useActiveSection` mede logo no primeiro render e a cada rolagem, servindo também à restauração de rolagem do voltar/avançar (T11). Testes: 4 da função pura (topo, meio, fora do outline e recolhido, sem outline) e 2 do hook com `getBoundingClientRect` simulado (rolagem restaurada no meio → `problema`; topo → `fontes`). Capturas `/tmp/quire-shots/v0-3/T4-outline-first-render-{dark,light}.png`: "Fontes" destacado ao abrir a ACME-142
- 2026-11-16 · T5 · spike do índice de referências (43bcdae); gate verde. Números em "Medições". **Latência e reindexação muito abaixo do orçamento** (consultas p95 ≤ 0,10 ms; reindexar um arquivo com FTS e referências p95 5 ms), **tamanho acima** (0,78× o texto com a gramática do design; 0,54× com um registro por token).
- 2026-11-16 · T5 · **PAROU: o spike contradiz a spec.** A gramática de requisito do `exban` (`[A-Z]{2,5}-\\d{2}`) casa, em texto corrido, com coisas que não são requisito: decisões de design (`TD-12`), IDs reservados de outra spec (`PRG-02`) e chaves de issue com dois dígitos (`BILL-31`). Na varredura das specs reais do Quire, **291 tokens em texto corrido** têm forma de ID e não são definidos na própria spec (23 na v0.1, 123 na v0.2, 145 na v0.3), e **nenhum** nos campos estruturados (`**Requirement**` e primeira coluna do `validation.md`). Na fixture `bill-31-invoice-export`, a própria chave `BILL-31` aparece 9 vezes como "ID não definido". Com a spec como está: a **LNT-02** (`unknown-id` quando "`**Requirement**`, `validation.md` ou texto cita ID que a spec não define; erro") daria 145 erros na spec da v0.3 e 9 na fixture, o que fere a **LNT-06** (fixtures limpas com zero problemas) e o risco de falso positivo que o design trata como alto; a **REF-08** mostraria cada `TD-NN` do design como referência quebrada no modo Ler; e a **A2** ("o ID citado em texto corrido de qualquer `.md`" é uso) e os TD-25 a TD-27 levam a isso. **Proposta para o autor decidir** (muda critério e TD, então não apliquei): (1) em texto corrido, um token com forma de ID (`[A-Z][A-Z0-9]*-\\d+`) é gravado **uma vez** como token e classificado **na consulta**: uso de requisito se a própria spec o define; chave de issue se existe uma spec com essa chave (mesmo projeto primeiro, depois os outros, como na REF-03); e texto comum, sem link, sem estilo de quebrada e sem lint, em qualquer outro caso; (2) nos campos estruturados (`**Requirement**`, primeira coluna da tabela do `validation.md`, `source` de lesson com forma de ID) o uso continua estrito: sem definição, é quebrado (REF-08) e `unknown-id` (LNT-02); (3) LNT-02 sem "ou texto", REF-08 com "ID inexistente" só para usos estruturados, A2 ajustada e um TD novo (TD-39, classificação de tokens na consulta) complementando TD-25 a TD-27; (4) orçamento de tamanho da REF-10 de ≤ 0,5× para **≤ 0,6×** o texto (medido 0,54× num corpus mais denso que uma spec real; latência sobra). A variante proposta foi medida no mesmo spike (`MERGED=1`): 0 usos indefinidos, 0,54× e os mesmos tempos. **Efeito na ordem:** T9, T10, T26, T13 e T27 dependem dessa decisão. T6, T7, T8, T22, T25, T16 e T28 não dependem dela, mas a regra do autor para spike que contradiz o design é parar e avisar antes de seguir, então o Bloco 1 parou aqui
- 2026-11-17 · autor · **proposta da T5 aprovada.** Aplicado na spec (A2: usos estruturados estritos e tokens de texto corrido classificados na consulta; REF-08 só para usos estruturados; LNT-02 sem "ou texto"; REF-10 com teto de 0,6×; caso de borda novo) e no design (extração com `kind` 1 como token de texto corrido; TD-39 novo, complementando TD-25 a TD-27). Decisão de forma do índice registrada na T5: as referências usam o `fts_docs`/`file_docs` da busca, sem segunda tabela de hashes. O Bloco 1 segue da T5. **Nota:** o `/tmp` da máquina foi limpo entre as sessões; as capturas da T3 e da T4 em `/tmp/quire-shots/v0-3/` se perderam e são refeitas ao fim do Bloco 1
- 2026-11-17 · T6 · spike do `git` em repositório grande (f683f82); gate verde. Números em "Medições". **Decisão:** HIS-08 confirmada (1ª página p95 de 85 ms com 50 mil commits e de 858 ms com 200 mil commits e a pasta em 1/2.000, sem commit-graph; com commit-graph, ≤ 68 ms; arquivo num commit p95 1,6 ms). Tempo limite de 5 s por chamada mantido; o `log` é lido em fluxo para mostrar o parcial se o limite for atingido; paginação por `--skip`. O `.git` ficou byte a byte igual em todas as rodadas. Design ajustado: `core.fsmonitor=false` em vez do valor vazio. **NÃO VERIFICADO:** disco frio e `git` antigo
- 2026-11-17 · T6 · **correção de processo:** o commit do spike (`f683f82`) entrou com o `cargo fmt --check` falhando, porque o encadeamento do gate passava por `| head`, que engole o código de saída. A formatação foi corrigida em 30cee06, com o gate verde, e a linha da T6 ganhou os dois hashes. Daqui em diante o gate roda sem pipe e só um gate verde libera o commit
- 2026-11-17 · T7 · spike do export (5ff2f4c); gate verde. Números em "Medições". **Decisões:** HTML pelo TD-33 confirmado (0,9 s a frio e 0,2–0,3 s depois; 258 KB; 0 script e 0 recurso remoto; Mermaid com `htmlLabels: false`, sem `foreignObject` e com o mesmo layout); PDF por **contêiner de impressão no próprio webview** + `print()` do Tauri (no Linux, `PrintOperation::run_dialog` do `wry` 0.57.2; no Windows, `window.print()`), com as fontes do app incorporadas no PDF; títulos agrupados com o bloco seguinte em `div.keep`, porque o WebKitGTK ignora `break-after: avoid` (5 títulos órfãos sem o agrupamento, nenhum com ele); sem número de página (o WebKit não implementa as margens de `@page`). Design atualizado (seção Export). Dependência nova: `hast-util-to-html` ^9.0.6, que já estava no lockfile como dependência indireta. A pasta `spike-export` e os scripts `spike-export:*` saem na T20. Nota: no locale pt-BR o nome da impressora de arquivo do GTK é traduzido; o spike roda com `LANG=C.UTF-8`. **NÃO VERIFICADO:** WebView2 inteiro e o diálogo do GTK pelo `print()` na janela real (clique humano)
- 2026-11-17 · T8 · spike do custo do lint (e1f48d9); gate verde. Números em "Medições": uma spec p95 de 0,5 ms (0,86 ms em disco), 300 specs em 140 ms numa thread, +6 MB. **Decisão:** lint da abertura inteiro, numa thread de fundo, depois da primeira varredura; lint incremental só da spec afetada na reconciliação. Orçamento da LNT-08 confirmado. Fase 1 (spikes) concluída
- 2026-11-17 · T22 · fixtures da v0.3 (0d56ecc); gate verde. **Decisão de forma:** em vez de mexer nos dois repositórios do `projects/` (que mudaria as contagens dos testes da v0.1 e da v0.2: listas de specs da varredura, do modelo e do CLI), as fixtures novas ficam num terceiro repositório, **`acme_lab`**, gerado em `<out>/lab/`, um segundo caminho de varredura. Conteúdo: `spec-10-clean` (zero problemas; o script faz os commits `(T1)` e `(T2)` tocando a pasta da spec e escreve os hashes curtos no `tasks.md` e os completos no `gates.jsonl`, num quarto commit); `spec-11-defects` (um defeito por regra da LNT-02, 12 no total, listados com regra, severidade, arquivo e linha em `fixtures/templates/acme_lab/expected-lint.json`); `spec-12-collide` (define `TOK-01` de novo); tokens de texto corrido que não são requisitos (`TD-12`, `PRG-02`, `BILL-31`, `TD-07`, `DEF-99`); `STATE.md` com `AD-001`. A mesma chave em dois projetos continua sendo a `acme-200`. Hashes determinísticos (duas gerações dão o mesmo `0fa5b15` no HEAD). Teste novo `tests/lab.rs` (hashes reais, `head` dos gates, linhas do `expected-lint.json` existentes, `lab/` fora do `projects/`, repositório limpo). Um teste existente foi ajustado: `overlapping_scan_paths_do_not_duplicate_instances` varre a raiz das fixtures, que agora tem o `lab/`; a referência passou a incluir o `lab/` dos dois lados, com a mesma igualdade estrita. `fixtures/README.md` atualizado. Os textos da spec citam o `expected-lint.json` "ao lado"; ele está no template do `acme_lab`, fora das pastas de spec, para não virar arquivo de nenhuma spec
- 2026-11-17 · T25 · `STATE.md` sintético (6e4bcea); gate verde. `acme_gateway/.specs/STATE.md` reescrito: `AD-001` em título (linha 6), `AD-002` no começo de item de lista depois de negrito (`- **AD-002:**`, linha 12), `AD-003` na primeira célula de uma linha de tabela (linha 19); usos em item que não começa pelo ID, em célula que não é a primeira e no meio de frase; `AD-001` definido de novo na linha 26; `AD-009` dentro de bloco cercado. Citações acrescentadas em `acme-170-rate-limit/design.md` (`AD-002`, `AD-003`, `AD-004` inexistente) e em `acme-142-service-tokens/notes.md` (`AD-001`). `fixtures/templates/acme_gateway/expected-refs.json` (na raiz do repositório de fixture, fora das pastas de spec, como o `expected-lint.json`) lista definições, usos, o indefinido e o ignorado; teste novo confere cada linha contra o workspace gerado e que os três formatos estão presentes. Nada nos testes da v0.1 e da v0.2 dependia do texto antigo do `STATE.md`
- 2026-11-17 · T9 · gramática, extração e resolução de referências no núcleo (16e9a55); gate verde. `quire-core::refs` com `RefKind` (0 requisito em uso estruturado ou definição, 1 token de texto corrido, 2 decisão, 3 `arquivo:linha`, 4 link), `extract` por arquivo com `FileRole`, `extract_lessons` (`source`), `definitions`, `resolve_requirement`/`resolve_decision`/`resolve_file_line`/`resolve_link`, `classify_token` (TD-39) e `same_project_first` (REF-03). `Preset` ganhou `decision_pattern` (`exban`: `AD-\\d{3}`), `file_line` (ligado nos dois presets) e `token_pattern` (`\\b[A-Z][A-Z0-9]*-\\d+\\b`, usado só quando o preset lê IDs ou chaves; o `generic` não lê tokens); `config.toml` aceita `decision_pattern` e `file_line` por preset, com erro no campo para regex inválida. **Detalhes decididos na implementação, dentro do design:** (1) `arquivo:linha` também é lido dentro de código inline, porque é onde ele costuma estar (`\`src/main.ts:12\``); IDs, tokens, decisões e links não; URLs inteiras são ignoradas; (2) no `STATE.md`, a definição exige o ID **no começo** do título, do item de lista (`-`, `*`, `+`, `N.`, `N)`, depois de negrito/itálico) ou da primeira célula — "## Notas sobre AD-001" é uso, mais conservador que "num título"; (3) em campo estruturado, só conta um token que case **inteiro** com o `id_pattern` (`ACME-142` não vira `ACME-14`); (4) o slug de âncora repete o do modo Ler (`pipeline.ts`) com uma tabela de letras latinas acentuadas (não há crate de normalização Unicode no workspace), e âncoras no estilo do GitHub (`#seção-1`) dão o mesmo slug; (5) `resolve_file_line` e `resolve_link` recusam caminho absoluto (inclusive `C:\\`), `..` que sai da raiz e link simbólico que aponta para fora (comparando caminhos canonizados). Testes: 12 unitários (lugares de cada ID, nada em código, normalização de `\\`, URL, links `<…>` e imagens, as três formas do `STATE.md`, `generic`, `source` de lesson, classificação, slugs, escopo de caminho e link) e 6 de integração sobre as fixtures (`expected-refs.json` batido **exatamente**; `TOK-01` em cada spec; tokens `SPEC-12`/`BILL-31` como chave e `TD-12`/`PRG-02` como texto; `acme-200` com dois destinos; `src/catalog.rs:999` fora do fim; links quebrados do `spec-11`; config com `decision_pattern` inválido)
- 2026-11-17 · T10 · referências no índice e comandos (92b8a4d); gate verde. **Esquema v3** (`user_version` 3; o v2 é reconstruído, teste novo): `refs` (documento, tipo, chave, papel, linha, coluna; índices por chave e por documento; `ON DELETE CASCADE` do documento) e `state_docs` (um `STATE.md` por raiz de repositório). **Decisão de implementação dentro do TD-27:** o documento deduplicado passou a ter como chave o hash de *papel do arquivo + assinatura da gramática + conteúdo*, porque a mesma linha gera referências diferentes em `spec.md` e `notes.md` ou sob outro preset; cópias idênticas em várias worktrees continuam viradas num documento só (o teste compara a contagem inserida com a extração de cada par distinto *papel, conteúdo* das fixtures, mais os `STATE.md`). `lessons.jsonl` virou documento sem linhas de FTS (só o `source`). O `gc` preserva os documentos dos `STATE.md`. `ReconcileReport` ganhou `references` (linhas inseridas), usado nos testes. `Index::references_in` (`TargetKind`: `requirement`, `specs`, `decision`, `file`, `text`, `broken`, com `specFile` quando o destino é arquivo da mesma pasta) e `Index::referenced_by` (`UsedKind`: `requirement` na própria spec com tokens de texto corrido da mesma spec; `decision` no projeto mais o `STATE.md` da raiz da instância; `issueKey` nas outras specs, sem contar a própria nem uma spec que define o mesmo texto como requisito), uma linha por *spec, arquivo, linha* (cópias idênticas uma vez), ordenadas spec → tasks → validation → lessons → outros. Comandos `references_at` e `referenced_by` no shell, bindings regenerados. **REF-10 medida** pelo teste ignorado `referenced_by_stays_within_budget_on_300_specs` (300 specs geradas, 2,1 MB de markdown): índice completo 335 ms, 14.256 referências, `referenced_by` p95 **13,3 ms** (orçamento 50 ms); fica acima do spike (0,1 ms) porque lê a linha citada do disco para o trecho. **Limite conhecido:** o watcher ignora `.specs/STATE.md` (teste da v0.1), então uma mudança só no `STATE.md` entra na próxima reconciliação de qualquer spec ou na varredura manual; registrado para o Bloco 2/T23 decidir se o watcher passa a observá-lo. Ajuste em teste existente: `search.rs` esperava `user_version` 2, agora 3
- 2026-11-17 · T26 · cadeia até a evidência no núcleo e comandos de `arquivo:linha` (566c9ab); gate verde. `quire-core::evidence::evidence_chain(pasta, preset, id)`: tarefas que citam o ID (estado, hashes e linha do checkbox), linhas do `validation.md` cuja primeira célula é o ID, e execuções do `gates.jsonl` cujo `head` começa com um hash de tarefa de 7 caracteres ou mais (com a linha do JSONL); `gap` diz onde a cadeia para (`no_tasks_file`, `no_task`, `no_commit`, `no_gate`). Shell: `evidence_chain`, `locate_file_line` (núcleo: `reference_index::locate_file_line`, `specFile` quando o destino é da pasta da spec, senão o caminho a partir da raiz; `\\\\` normalizada) e `open_in_default_app`, que passa por `refs::resolve_repo_file` (arquivo existente, sob a raiz, sem escapar por link simbólico) antes de chamar o `opener`; o lançamento é uma função injetada, e o teste prova que ela não roda para `..`, caminho absoluto, arquivo inexistente nem pasta. Teste pelo IPC: `TOK-01` da `spec-10-clean` chega à T1, à linha 5 do `validation.md` e ao gate cujo `head` começa com o hash dela; `DEF-03` da `spec-11` para em `no_task`; `arquivo:linha` da pasta e de código; recusa de caminho fora do repositório. Bindings regenerados
- 2026-11-17 · T13 · motor de lint, regras e configuração (a8ba2d2); gate verde. `quire-core::lint`: `Rule` (dez regras com nome estável e severidade padrão: erro para `duplicate-id`, `unknown-id`, `unknown-dependency`; informação para `criterion-without-evidence`; aviso para o resto), `Severity` (`error`, `warning`, `info`, `off`), `Problem` (regra, severidade, arquivo, linha, parâmetros), `SpecInput::read` (só lê: `.md` da pasta e o `STATE.md` da raiz; ignora temporários do Quire, binário e acima de 4 MB), `lint()` e `message_en()`. `Config` ganhou `lint: LintSettings` (as tabelas `[presets.X.lint]` e `[projects.X.lint]`, com `specs."pasta"`, guardadas como texto) e `Levels::resolve`/`Levels::warnings` (regra ou nível desconhecido viram `LintWarning`, nunca erro de config). **Pré-condições (LNT-06):** regras de requisito só com `id_pattern`; regras de tarefa só com `TasksGrammar::Phases` e ao menos uma fase reconhecida; **`criterion-without-task` só quando alguma tarefa da spec tem `**Requirement**`** (uma spec que não rastreia requisitos teria todos os critérios apontados; nesse caso só as tarefas sem `Requirement` aparecem); `criterion-without-evidence` só com `validation.md`; `progress-mismatch` casa as linhas da tabela por número de fase (por posição quando as fases não têm número); `broken-reference` e `dead-link` em todo `.md`; tokens de texto corrido nunca. **Testes:** lista do `expected-lint.json` batida exatamente (12 problemas) e zero nas specs limpas; hash de todo o repositório do laboratório antes e depois (LNT-01); pré-condições; `generic` só com `dead-link` e `broken-reference`; tokens de prosa; níveis preset → projeto → spec com avisos; mensagens em inglês. **Lint das próprias specs do Quire** (teste ignorado `lint_the_quire_specs`), que revelou **dois falsos positivos meus, corrigidos aqui:** `4.5:1` (razão de contraste) lido como arquivo `4.5` → a extensão agora começa por letra; `spec.md:233` (exemplo do `spec-format.md` para o `source` de lesson) procurado na raiz → **`arquivo:linha` é procurado na raiz (A5) e, se o arquivo não existir lá, na pasta da spec**, sempre sem sair do repositório (`refs::resolve_file_line_in`, usado também pelo índice e pelo `locate_file_line`). Resultado final: v0.1 1 aviso, v0.2 2, v0.3 7, todos `broken-reference` que de fato não resolvem pela regra (caminhos citados relativos a `apps/desktop`, exemplos de `arquivo:linha` dentro de código inline, `AD-xxx` num repositório sem `STATE.md`, como a spec manda); nenhum erro
- 2026-11-17 · T27 · lint incremental no shell (6566923); gate verde. Módulo `lint_view` no shell: `after_scan` roda na thread da varredura logo depois do `run_scan`, pega a lista de cópias no índice e **solta a trava antes de lintar**; numa varredura completa linta todas as cópias, numa varredura por mudança só as pastas que mudaram; guarda contagens por cópia (`LintCache` no `AppState`, só erro e aviso; informação não conta) e emite `lint://changed` com as cópias. **Desvio de forma do design:** o evento leva `instanceIds` (lista de cópias), e não `{ spec }`, porque uma varredura completa linta todas de uma vez e as cópias divergentes de uma spec têm problemas diferentes. Comandos `lint_spec` (problemas de uma cópia e os avisos de config que o lint ignorou para ela; atualiza a contagem) e `lint_summary`. Bindings regenerados. **Medido no teste do shell** (build de debug, fixtures com o laboratório, 15 cópias): lint de tudo **29 ms**; `lint://changed` **75 ms** depois do pedido de varredura de uma pasta (orçamento LNT-05: 1 s). A primeira medida deu 359 ms: `refs::extract` recompilava as regex de link e de caminho a cada arquivo; agora são estáticas (`OnceLock`), como a de tarefa do lint. `list_projects` não espera o lint: o lint roda depois da reconciliação e sem a trava do índice. **NÃO VERIFICADO:** o mesmo tempo no Windows (CI)
- 2026-11-18 · T16 · `git` somente leitura e comandos de histórico (33b18ed); gate verde. `quire-core::history`: lista fechada (`log`, `show`, `cat-file`, `diff-tree`, `diff`, `rev-parse`, `ls-tree`; teste prova que `commit`, `checkout`, `reset`, `fetch`, `gc`, `status` e `add` são recusados antes de rodar), endurecimento do TD-31 (com `core.fsmonitor=false`, decidido na T6) e remoção de `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE`/`GIT_EXTERNAL_DIFF` do ambiente, hash validado (4 a 40 dígitos hexadecimais) e caminho validado (relativo, sem `..`, sem raiz, sem `-` no começo, depois de `--`), teto de 16 MB, tempo limite de 5 s, cancelamento por `Cancel`. `log` paginado (50 por página, `--skip`), com `partial` quando o tempo limite corta a caminhada (o último registro incompleto é descartado) e `shallow`; `resolve` distingue não encontrado de ambíguo (`rev-parse --disambiguate` + `cat-file --batch-check`, só commits); `files_at` por `cat-file --batch`; `changes` entre dois commits por `diff --name-status` e **commit × disco lido pelo app** (`ls-tree` + `cat-file` contra os arquivos no disco, com CRLF/LF dobrados, para um checkout CRLF de um arquivo LF não aparecer como mudança); `commit` com metadados, arquivos e o antes/depois dos arquivos da pasta (raiz: antes vazio). **Testes de integração (8):** todas as operações no histórico real do laboratório com o `.git` byte a byte igual; commit × disco; **configuração hostil** (`core.fsmonitor`, `diff.external`, `diff.x.textconv` com `.gitattributes`, `core.pager`) com **passo de controle** que mostra o `git` comum criando o arquivo-sentinela, e o módulo não criando; validação antes de chamar o `git` (binário inexistente daria outro erro); fora de repositório; "git" que dorme além do limite (parcial no `log`, erro tipado nos outros, cancelamento, e nenhum processo sobrando, conferido em `/proc`); clone raso; prefixo ambíguo entre 1.500 commits e paginação. Shell: `history_log`, `history_file` (só nome de arquivo da pasta), `history_changes`, `history_commit` e `history_cancel`, com `callId` registrado no `AppState` e o `git` em `spawn_blocking`; teste pelo IPC no laboratório (o hash curto do `tasks.md` abre o commit da T1). **Só o CI do Windows confirma:** os caminhos `file:///C:/` do clone raso, o `core.fsmonitor` apontando para um script `.sh` (no Windows o teste não tem o passo de controle) e o teste do processo lento, que é só Unix
- 2026-11-18 · T28 · modelos do preset e criação de arquivo ausente no núcleo e no shell (edfb276); gate verde. `quire-core::template`: modelos do `exban` (`spec.md` com o título e as dez seções fixas do `spec-format.md`; `summary.md` com `Em uma frase`, `Fases` e os marcadores de progresso vazios, `Onde parou` e `Journal`; `validation.md` com o cabeçalho da tabela de critérios e as seções fixas; `design.md` e `tasks.md` só com o título), `{key}` e `{title}` preenchidos (o título vem do traço do primeiro título do `spec.md`, senão do nome da pasta sem a chave), sobrescrita por arquivo em `[presets.X.templates]`; `missing_files` (só `.md` primários de presets por nome; o `generic` não tem nenhum); `create_missing` pela escrita exclusiva do pipeline da v0.2 (`save_with` com `Expect::Absent`). Recusas (NEW-03): nome que não é de um componente, JSONL, não `.md`, não primário, sem modelo, pasta de spec inexistente; arquivo existente ou criado no meio-tempo vira `write_conflict` e fica intacto byte a byte; classe bloqueada vira `write_unreliable_fs` (teste com um `Fs` que se diz `WslUnc`); pasta sem permissão não cria nada. Shell: `SpecDetail.missingFiles` e `create_spec_file`, que devolve o arquivo como o `open_for_edit` e pede a reconciliação da pasta; teste pelo IPC na `spec-12-collide` (cria o `validation.md` com `# SPEC-12 — Mesmo ID em outra spec`, aba visível em 26 ms, lint já com `criterion-without-evidence`, conflito na segunda vez, recusas). Quatro testes do frontend ganharam `missingFiles: []` no `SpecDetail` de mentira (o campo é obrigatório no tipo gerado). **Gate falhou uma vez, corrigido:** o teste do "git" lento falhou com "Text file busy" (ETXTBSY): o script executável gravado pelo teste pode estar aberto num filho que outra thread de teste está criando; os testes que executam scripts gravados por eles agora repetem a chamada só nesse erro. O app nunca grava executáveis
- 2026-11-18 · fim do Bloco 1 · relatório no topo. Capturas da T3 e da T4 refeitas em `/tmp/quire-shots/v0-3/` (o `/tmp` tinha sido limpo); a saída headless foi recriada com escala 2 e voltou para 1 (`hl.monitor`) antes das capturas. Gate de fase verde no último commit de código (`edfb276`)
- 2026-11-18 · autor · **revisão do Bloco 1 aprovada e feedback de uso ok** (sem mudança de escopo). T3 e T4 marcadas `[x]` (revisão visual feita pelo autor sobre as capturas de 2026-11-18). Pedido do autor: finalizar a v0.3, ou seja, executar o Bloco 2 (T11 → T12 → T14 → T15 → T24 → T17 → T18 → T19 → T20 → T21 → T23) e o gate final, com as mesmas regras do Bloco 1; push, PR, tag e a T1 continuam com o autor
- 2026-11-18 · T11 · links no modo Ler, "Referenciado em" e voltar/avançar (8198ad0); gate verde, **aguardando revisão visual**. **Como:** o pipeline grava a linha de origem de todo elemento em `data-src` (o `data-line` continua só nos blocos do topo, que a rolagem do Dividir usa); `features/references/annotate.ts` anota a árvore `hast` com o que o `references_at` resolveu: tokens com forma de ID e `arquivo:linha` viram `span[data-ref]` (código inline só quando é uma citação; blocos de código e links nunca), e cada definição de critério ganha um chip `span[data-def]` no elemento mais interno da sua linha (o `<!-- ID -->` não é renderizado). Os componentes do Markdown leem um contexto: link resolvido vira `button` real; quebrado ganha sublinhado ondulado na cor de aviso, `title` e o motivo em `sr-only`, e não navega; `arquivo:linha` de código fica com sublinhado pontilhado (ações na T12); link relativo resolvido navega no app. Destinos: requisito → `spec.md` na linha, com destaque (`ref-flash`); chave com uma spec → a spec; com várias → painel de escolha (nunca escolhe sozinho); decisão → painel com a definição do `STATE.md` e o botão de abri-lo no aplicativo padrão. "Referenciado em" na coluna da direita (320 px), agrupado por spec e arquivo, marcando definição e outro projeto; gatilhos: chip do ID, decisão, "Specs que citam <chave>" no cabeçalho. Chips de requisito no **painel de detalhe da tarefa** (na lista, o chip fica dentro do botão da linha) e `source` de lesson com forma de ID levam ao critério (`followRequirement`). **Voltar/avançar** (`features/navigation`): pilhas em memória de até 100 posições (spec, cópia, arquivo, rolagem); Alt+←/→, botões laterais do mouse e botões na barra do topo (desabilitados sem destino); toda ida passa pela guarda; posição de spec ou cópia que sumiu é pulada com aviso. Empurram posição: referências, "Referenciado em" e o voltar/avançar; a busca, a palette e o CLI continuam como estavam (a spec pede que empurrem também; fica para a T23 conferir). Testes: 3 da anotação e 4 do app inteiro com IPC simulado (TOK-01 no `tasks.md` abre o `spec.md` com a linha 5 destacada; voltar e avançar por botão e teclado; referência quebrada sem ação e com o motivo; chip → painel → linha; Alt+← com alteração não salva mostra a guarda e Cancelar mantém tudo). O `test-setup.ts` ganhou um `scrollIntoView` vazio (o jsdom não tem layout). Gancho de dev `?uses=<ID>` para as capturas. Contraste: aviso sobre o fundo 6,0:1 no claro e acima disso no escuro. Capturas: `/tmp/quire-shots/v0-3/T11-refs-{dark,light}.png` (spec-11, quebrados e chips) e `T11-referenced-by-{dark,light}.png` (spec-10, painel de TOK-01)
- 2026-11-18 · T11 · complemento (988b173): a busca (abrir resultado), a palette (abrir spec) e o CLI (`quire open`) passam a empurrar a posição atual antes de navegar (`remember()` da navegação, depois da guarda que cada um já fazia), como o design pede para toda navegação; o item que eu tinha deixado para a T23 está feito. Gate verde, 215 testes vitest
- 2026-11-18 · T12 · cadeia até a evidência e `arquivo:linha` clicável na interface (6cf5f6e); gate verde, **aguardando revisão visual**. O "Referenciado em" de um critério chama também o `evidence_chain` e mostra, antes dos usos, a seção "Da spec à evidência": tarefas (ID, título, concluída/pendente, hashes; levam à linha do `tasks.md`), linhas do `validation.md` (status e evidência; levam à linha) e gates (`gates.jsonl:N`, nível, status, commit; abrem a aba de gates), e a frase de onde a cadeia para (`no_tasks_file`, `no_task`, `no_commit`, `no_gate`). `CodeRef`: um `arquivo:linha` fora da pasta da spec vira botão com menu (`role=menu`; fecha com Esc ou clique fora) com "Abrir no aplicativo padrão" (`open_in_default_app`, que só abre arquivo existente sob a raiz) e "Copiar <caminho:linha>" (`navigator.clipboard`; o aviso de copiado vai para leitor de tela). `source` de lesson que é `caminho:linha` passa pelo `locate_file_line`: arquivo da pasta → aba e linha; código → o mesmo menu. Testes novos (2) no teste do app inteiro: cadeia com T1, `validation.md:5` e `gates.jsonl:1`, e o clique na T1 leva ao `tasks.md`; menu do código com as duas ações e "Abrir" chamando o backend com `(10, \"src/a.rs\")`. Um laço de render meu (seletor do store devolvendo objeto novo) foi pego pelo teste e corrigido antes do commit. Capturas `/tmp/quire-shots/v0-3/T12-chain-{dark,light}.png` (spec-10, cadeia real do laboratório: T1 `860bf4b`, `validation.md:5`, `gates.jsonl:1`). O menu aberto não tem captura (abre por clique). **E2E parcial** (critério → gate só com cliques e de volta com Alt+←) vai para o roteiro da T23
- 2026-11-18 · T14 · painel de problemas e selos (89835aa); gate verde, **aguardando revisão visual**. `features/problems`: store com contagens por cópia (`lint_summary`) e o relatório da cópia aberta (`lint_spec`), atualizado pelo `lint://changed` (contagens sempre; o painel quando a cópia aberta está na lista). Selo de erros e avisos (ícone + número; `aria-label` com os dois números) no cabeçalho da spec, como botão que abre o painel, e na lista lateral, como `role=img` dentro do botão da linha; informação não conta. Painel na coluna da direita (320 px, depois do "Referenciado em"): problemas por severidade, arquivo e linha, com ícone e palavra da severidade (não só cor), regra, mensagem traduzida a partir da regra e dos parâmetros (`problemMessage`; o backend não manda prosa) e `arquivo:linha`, que leva à linha pela navegação; abaixo, as entradas do `config.toml` que o lint ignorou. A primeira tela não espera o lint: as contagens chegam depois, pelo comando e pelo evento. **Achado na captura e corrigido:** a mensagem de linha além do fim saía "(0 linhas)", porque o lint não mandava o tamanho do arquivo; o `broken-reference` ganhou o parâmetro `lines` (teste confere 8 no `catalog.rs`). Teste do app inteiro: selos 1 erro e 1 aviso no cabeçalho e na lista (informação fora), painel com as mensagens e a severidade "informação", entrada de config ignorada, clique leva ao `tasks.md`, e um `lint://changed` atualiza painel e selos. Gancho de dev `?problems=1`. Capturas `/tmp/quire-shots/v0-3/T14-problems-{dark,light}.png` (spec-11 com os 12 problemas; a ACME-142 e a ACME-170 mostram avisos reais das fixtures da v0.1)
