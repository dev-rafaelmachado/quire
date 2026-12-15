# Design: QUIRE v0.4 — Triagem

**Spec:** `spec.md` (mesma pasta)
**Status:** lote 1 aprovado; método e orçamentos do TEC-10 aprovados (a mudança do A2a sobe para 75 ms no p95 em 2026-12-11)

## Decisões

As decisões do autor estão em `spec.md`. As técnicas estão em "Tech Decisions" (TD-xx) abaixo. Nada aqui muda um critério de aceite; quando o design não couber num critério, o critério é discutido antes.

## Ponto de partida (HEAD `a4b00d6`, lido no código)

| Área | Hoje | Onde |
| --- | --- | --- |
| Fila de varredura | `Queue { running, rerun, dirs }`. O worker lê `rerun` numa tomada do lock e o guard `Running` limpa `running` noutra. Um pedido entre as duas se perde até o próximo pedido (C1). | `apps/desktop/src-tauri/src/live.rs:22` |
| Erros do watcher | `watch_start` vira "Watcher off" sem motivo; erros de tempo de execução do `notify` só vão ao log | `apps/desktop/src-tauri/src/live.rs:162`, `crates/quire-core/src/watch.rs:376`, `apps/desktop/src/features/workspace/WorkspaceStatus.tsx` |
| Resultado de gate | `GateRun::failed()`: `status == fail`, senão `exit != 0`. Status desconhecido ou registro sem status e sem exit conta como aprovado. A interface repete a regra em `isFail` (diverge para `status: ""`). | antes da T3; agora `crates/quire-core/src/gate.rs` |
| Último gate | `newest_first` ordena `ts` como texto | `crates/quire-core/src/parse/jsonl.rs:120` |
| Nota de tarefa | `Task.note: Option<String>` (trechos unidos por ` · `), sem categoria | `crates/quire-core/src/parse/tasks.rs:213` |
| Bloqueios | não lido em lugar nenhum | — |
| Tom do status | regex fixa em português na interface | `apps/desktop/src/features/spec-view/MetaStrip.tsx:13` |
| Escopo de arquivo | só as referências de código checam contenção (canonicalize + prefixo). Leitura, escrita, scan e export seguem links simbólicos sem checar o destino. | `crates/quire-core/src/refs.rs:543`, `crates/quire-core/src/write.rs:385`, `apps/desktop/src-tauri/src/commands.rs:510`, `crates/quire-core/src/scan.rs:237` |
| Estado do usuário | nenhum persistido; recentes da paleta e projetos recolhidos só em memória | `palette/store.ts`, `workspace/store.ts` |
| Índice | `dirs::data_dir()/quire/index.sqlite` ou `QUIRE_INDEX` (absoluto, sem `.specs`) | `crates/quire-core/src/index.rs:213`, `apps/desktop/src-tauri/src/state.rs:34` |
| Tokens | 15 cores por tema, sem `--line-strong` nem `--err`; `tokens.test.ts` confere contraste ≥ 4.5:1 dos pares de texto | `docs/design/tokens.css`, `ui/tokens.test.ts` |
| Layout | barra 48 px, sidebar 272 px fixa, coluna direita 248 ou 320 px, sem recolher. Janela mínima 960×600. | `app/Shell.tsx`, `tauri.conf.json` |
| Teclado | abas sem roving tabindex nem setas; `Segmented` é `role="group"` com `aria-pressed` | `spec-view/Tabs.tsx`, `ui/Segmented.tsx` |
| Escala | `three_hundred_specs_list_from_cache_under_one_second` roda no CI; busca e referências a 300 specs são `#[ignore]` | `crates/quire-core/tests/` |

## Architecture

```mermaid
graph TD
  subgraph core[quire-core]
    parse[parse: tasks, summary, header, jsonl] --> state[state: categoria da nota, bloqueio, tom do status]
    parse --> gate[gate: resultado e último gate R2]
    vocab[preset + config: vocabulário] --> state
    scope[scope: verificação de destino] --> read[leituras, escrita, scan, export]
    state --> triage[triage: sinais e fila]
    gate --> triage
    lint[lint] --> triage
    seen[userstate: visto, recentes] --> triage
  end
  subgraph app[desktop]
    live[live: fila de varredura] --> triage
    triage --> queue[tela Precisa de mim]
    gate --> gates[aba Gates]
    state --> meta[MetaStrip]
  end
```

Toda regra de estado mora no núcleo (P1). A interface recebe valores prontos (`outcome`, `category`, `tone`) pelos bindings gerados.

## Components

### C1: fila de varredura (`live.rs`)

- A lógica da fila sai para um tipo puro `ScanQueue` (sem Tauri), com duas operações sob o mesmo mutex:
  - `request(dirs) -> Start | Queued`;
  - `finish() -> Again(dirs) | Idle`. Em `Idle`, `running` vira `false` **na mesma seção** em que se viu `rerun == false` (WAT-02).
- O worker vira `loop { scan(dirs); match queue.finish() { Again(d) => dirs = d, Idle => break } }`. O guard de pânico continua, mas só age se o worker sair sem passar por `finish`.
- Teste de interlevação (WAT-01): o worker de teste recebe um gancho `before_finish` que espera numa `Barrier`; o teste faz o pedido nesse ponto e solta a barreira. Sem `sleep`. Um segundo teste usa o mesmo gancho depois do `finish` para cobrir o outro lado.
- Erro (WAT-03): `WatchStatus` ganha `error: Option<String>`. Falha de `run_scan` ou de início do watcher grava o motivo; a próxima varredura concluída limpa. A barra de status mostra o motivo, não só "Watcher off".
- Medição (WAT-04): instantes `event_at` (callback do watcher) e `queue_at` (evento `SpecChanged` emitido) registrados no log de diagnóstico; o polling é medido à parte com `PollWatcher` e intervalo configurado.

### C2: resultado de gate (`gate.rs`, novo)

- `enum GateOutcome { Passed, Failed, Unknown }` e `fn outcome(&GateRun) -> GateOutcome`, implementando a tabela das stories literalmente (falha explícita ou `exit != 0` vence; `pass` ou `exit == 0` sem evidência de falha aprova; resto desconhecido). `status` é comparado sem diferenciar maiúsculas e com espaços aparados; `""` conta como ausente.
- `GateCounts { passed, failed, unknown }` substitui `passes`/`fails`.
- R2: `fn last_gate(runs, level: Option<&str>)` ordena por data **válida** (RFC 3339 com `chrono`/`time`, já no workspace se houver; senão parse manual de `YYYY-MM-DDTHH:MM:SS[.f]Z|±hh:mm`); empate ou sem data resolve pela posição no arquivo, a última vence.
- `get_gates` passa a devolver `outcome` por registro e `GatesState::{Missing, Unreadable { reason }, Read { runs, skipped_lines }}` (GAT-05). Linha truncada continua em `skipped_lines`, fora dos totais (GAT-02).
- `logs-view/store.ts` perde `isFail` e usa `run.outcome` (GAT-04). Um teste de contrato garante que nenhum arquivo da interface compara `status` com `"fail"`.

### A1b: estado de tarefa e de spec (`state.rs`, novo; depois da aprovação)

- `NoteCategory { Blocked, Review, Ci, Other }`, `TaskState { category: Option<NoteCategory>, note: Option<String> }`.
- `Blockers { Clear { remark: Option<String> }, Blocked { text: String }, Unknown }`, lido do `## Onde parou` (nomes `Clear`/`Blocked` no lugar de `None`/`Some` para não colidir com `Option`).
- `StatusTone { Done, Review, Stopped, Active, Unrecognized }`.
- Vocabulário: `StateVocabulary { note: BTreeMap<NoteCategory, Vec<String>>, status: … , none_words: … }` no `Preset`, com extensão por `[presets.<p>.state.*]` e `[projects.<p>.state.*]` (o mais específico vence; uma frase inválida vira aviso do lint de config).
- O `Task` mantém os trechos separados (`notes: Vec<String>`) para que a precedência seja aplicada por trecho; `note` continua existindo para a interface atual.
- `MetaStrip` passa a receber o `tone` do núcleo (STA-16).

### C4a: verificação de escopo (`scope.rs`, novo)

```rust
pub enum Scope { Inside(PathBuf), Outside, Broken }
pub fn check(worktree: &Path, path: &Path) -> Scope
pub fn open_checked(worktree: &Path, path: &Path) -> Result<(File, PathBuf), ScopeError>
```

- `check` canonicaliza a raiz e o caminho e exige o prefixo (o mesmo método de `refs.rs`, que passa a usar este módulo). Junções do Windows são resolvidas por `canonicalize`.
- `open_checked` abre o caminho canônico e confere, pelo arquivo já aberto, que é o mesmo (`dev`/`ino` no Unix, `file_index` no Windows) que foi verificado. Se mudou entre a verificação e a abertura, verifica de novo (SCP-04).
- Consumidores (SCP-05): `read_known`, `jsonl_text`, `open_for_edit`, `write::resolve`, `scan::list_files`, imagens do export e, depois, triagem, "visto" e contexto copiado.
- Destino externo: o arquivo aparece na lista com estado "fora da worktree" e não é lido. Link quebrado: estado "link quebrado" (o que `write` já faz para gravação).

### A3a: armazenamento local (`userstate/`, novo)

- **Onde:** `<diretório do índice>/user-state/`, com o índice em `QUIRE_INDEX` ou no padrão. Diretório `0700`, arquivos `0600` no Unix; no Windows a pasta e os arquivos recebem uma ACL protegida (sem herança da pasta de cima) com uma entrada só, para o usuário que roda o app, e a falha em aplicá-la impede a gravação (`crates/quire-win-acl`, TD-07); um local que outra conta controla é recusado sem gravar, e desde a v0.4.2 a checagem cobre a rota inteira, da raiz do volume até `user-state` (TD-07, complemento de 2026-12-15). Documentado no README.
- **Arquivos:**
  - `navigation.json`: recentes, última spec, filtros, recolhimentos e `layout` (`sidebarCollapsed`, `rightCollapsed`, da T9; arquivo antigo sem o campo lê as duas colunas visíveis). Pequeno; gravado com temporário + `fsync` + `rename`.
  - `seen.sqlite`: marca por arquivo (`identity`, `hash`, `seen_at`) e a base de diff (texto da última versão vista). SQLite com `secure_delete=ON` e `journal_mode=DELETE`.
- **Esquecer** (USR-06/07): "Esquecer o que vi" fecha a conexão e apaga `seen.sqlite` e seus arquivos de journal, depois recria vazio; "Esquecer o estado" faz o mesmo com `navigation.json`. Um teste interrompe a operação no meio (gancho) e confere que, ao reabrir, não há base antiga legível.
- **Limites:** só Markdown ≤ 2 MB por arquivo (o limite que o app já usa); orçamento global proposto de **64 MB** de texto de base. Ao estourar, apaga as bases com `seen_at` mais antigo até caber; a marca (hash) fica e a interface diz "diff indisponível".
- **Primeira execução** (USR-02): a primeira varredura grava só hashes, sem texto, e conta tudo como visto.
- **Falhas:** arquivo ausente, corrompido (`PRAGMA integrity_check` falho) ou de versão desconhecida (`user_version`) abre vazio, registra "estado local recriado" sem conteúdo e recria. Disco cheio ou sem permissão mantém a versão anterior (a transação não comita) e avisa na barra de status.
- **Logs:** nenhum texto de base vai para log ou diagnóstico; o erro cita só a identidade.

### B6a e B6b: tokens

- `--line-strong` nos dois temas, escolhido para ≥ 3:1 sobre `--bg`, `--side`, `--panel` e `--raise` e sobre `--acc-bg` (seleção). `tokens.test.ts` ganha uma lista `CONTROL` de pares a 3:1.
- `--err` e `--err-bg`: matiz vermelho que a Iris aprovar, texto ≥ 4.5:1 sobre os quatro fundos e sobre `--err-bg`, ícone ≥ 3:1. O teste ganha os pares.
- **Exceção da nota de revisão** (autor, 2026-12-10, depois da pré-revisão da Iris): a nota "espera pessoa" e o status de mesmo nome ficam em `--acc` (azul); `--warn` só para problema (nota bloqueada, EOL misto, não salvo, versões divergentes, aviso de lint). Nota de revisão e chip de requisito, ambos azuis, se distinguem por ícone (pessoa, contra nenhum) e palavra (o texto da nota contra o ID em fonte mono). Registrado também em `docs/design/README.md` e no ERR-02.
- Alvos mínimos (VIS-03): utilitário `min-h-6 min-w-6` (24 px) nos chips clicáveis, na seta da falha e no fechar nota.

### B7: layout adaptável

Dois limites em pixels CSS (largura de `window.innerWidth`, que já vem ajustada ao zoom; nada é dividido de novo pelo fator de zoom):

| Limite | Valor proposto | Por quê |
| --- | --- | --- |
| **L1:** coluna direita vira painel sobreposto | **< 1100 px** | 272 (sidebar) + 320 (coluna larga) + 508 de centro, o mínimo para uma linha de leitura de ~60 caracteres com margens |
| **L2:** sidebar vira recolhível (gaveta) | **< 800 px** | com a coluna direita já em painel, 272 + 528 de centro; abaixo disso a sidebar fixa espreme o texto. 960 px a 150% dá 640 px, abaixo do limite. |

- **Decisão do autor (2026-12-10): a gaveta fica como está.** A janela mínima continua em 960×600 px lógicos (`tauri.conf.json`), e o limite L2 (< 800 px CSS) continua valendo. A gaveta existe para zoom alto: 960 px a 150% dá cerca de 640 px CSS, e a 125% dá 768 px. O roteiro E2E da T27 cobre os dois zooms. Ressalva técnica registrada na T9: px lógicos e px CSS são a mesma unidade, então só um zoom da página baixa a largura CSS abaixo de 960, e por isso o app ganha zoom próprio (decisão do autor no mesmo dia, T31): `getCurrentWebview().setZoom()` com `core:webview:allow-set-webview-zoom`, de 80% a 200% em passos de 10%, `Ctrl+=`/`Ctrl++`, `Ctrl+-` e `Ctrl+0`, valor no `navigation.json` junto do `layout`, controle em Preferências e aviso breve na barra de status. Não usa `zoomHotkeysEnabled` (polyfill de 20% por passo no Linux e no macOS, zoom nativo do WebView2 no Windows). Os limites continuam lendo `window.innerWidth`, que já vem ajustada ao zoom.
  - Nota da T31 (dev, 2026-12-10): com passos de 10%, 125% não é alcançável. O caso intermediário do roteiro passa a ser 130% (cerca de 738 px CSS, já abaixo de 800); 120% dá 800 px, exatamente no limite, e mantém a sidebar encaixada. Conferido ao vivo no WebKitGTK: a 150% o `innerWidth` cai para cerca de 640 e a gaveta aparece.
  - Rodada 2 da T31: a altura disponível vem de `window.innerHeight`, que já considera o zoom. Abaixo de 500 px CSS a barra lateral rola inteira. Nas janelas mais altas a lista de projetos tem pelo menos 96 px CSS e rola separadamente.
  - Na tela inicial abaixo de 680 px CSS, aparecem até dois recentes além de "Continuar". Abaixo de 560 px CSS, os recentes ficam no botão "Ver mais" e o cartão da cópia indisponível começa recolhido. Abaixo de 450 px CSS, "Filtros da fila" recolhe os controles e mantém os filtros ativos visíveis. Isso permite ver o primeiro motivo da fila na janela de 960×600 a 150%.
  - Na spec abaixo de 450 px CSS, "Estado e ações" fica junto das abas. O botão abre a faixa de estado, os metadados e os modos Ler, Editar e Dividir quando disponíveis. Enquanto há edição, a barra do editor continua à vista.
  - Revisão da T16 (dev, 2026-12-11): abaixo de 600 px CSS de altura, a linha de metadados começa fechada. A escolha da pessoa na sessão (abrir ou fechar) vale mais que a altura. Entre 450 e 600 px, Ler, Editar e Dividir ficam junto das abas quando a barra só teria esses modos. Se o arquivo está bloqueado, há edição ou erro, eles continuam em linha própria. Medido no app a 960×700: a 150% o texto fica com 305 de 466 px CSS (65% da janela), e a 200% com 233 de 350 px (67%). Na faixa, o título da próxima tarefa é o primeiro a ceder: ele encolhe, até sumir, antes que algum item vá para a segunda linha. "Próxima Txx" e os outros itens ficam inteiros. Os itens só quebram linha quando não cabem nem sem o título. O título completo continua na dica e no nome acessível. Quando "Visto" e "Metadados" não cabem na linha ao lado dos itens sem o título, vão para "···". A conta usa a largura natural deles, medida enquanto estão na linha. Assim o título cede antes de as ações irem para "···", e a dobra não muda quando muda o título. Medido no app a 960×700 com a barra lateral aberta: a 100% e a 150% a faixa fica em uma linha; a 200% ela só abre por "Estado e ações" e pode ter duas linhas, porque os itens não cabem nem sem o título.
- Os testes renderizam o `Shell` em 1099, 1100, 1101 e 799, 800, 801 px (UX-03 sem segunda divisão).
- Painel: `role="dialog"` com `aria-modal="true"` quando sobrepõe; o fundo recebe `inert`. Fechado, sai da árvore (`hidden`). Abre por botão e atalho (`Ctrl+B` para a sidebar e `Ctrl+Shift+B` para a coluna direita; não `Ctrl+Alt+B`: no Windows o AltGr chega como Ctrl+Alt, e em teclados onde AltGr+B digita um caractere o painel abriria durante a digitação; desktops Linux também reservam Ctrl+Alt+letra. O handler impede o "negrito" do WebKitGTK em conteúdo editável); Esc fecha e devolve o foco ao botão que abriu.
- Só o clique explícito em recolher grava a preferência (`navigation.json`); a largura estreita aplica o modo painel sem tocar a preferência.
- Ultrawide: o conteúdo central segue a largura máxima de leitura do guia (`max-w` do `MarkdownView`), centrado; a barra superior continua alinhada à sidebar.
- O resize não desmonta o editor: o `Shell` muda só a forma das colunas, com o mesmo componente filho (LAY-04, teste com texto não salvo).

### B4a: primitiva de teclado

- Hook `useRovingFocus({ orientation, loop, onSelect })` em `ui/roving.ts`: um único `tabIndex=0`, ←/→ (ou ↑/↓), Home, End, seleção acompanha o foco nas abas.
- `Tabs` e `Segmented` passam a usar o hook; `Segmented` vira `role="radiogroup"` com `role="radio"` e `aria-checked`.
- `Ctrl+1…5`, `Ctrl+[` e `Ctrl+]` ficam num registro de atalhos que só entrega ao componente ativo. A troca passa pelo `confirmLeave` que já existe para texto não salvo; cancelar restaura seleção e foco (KBD-03).

### B4b: teclado na sidebar (T20)

- Enter numa spec abre a spec e leva o foco ao documento, de propósito: quem abriu quer ler, e é o mesmo comportamento do clique. A lista guarda a spec aberta como a sua única parada de Tab, então voltar por Shift+Tab ou Tab cai nela, e não no topo da lista. Observação da Iris na revisão da T20 (2026-12-11), registrada como decisão.

### B4c: teclado nas tasks e folha de atalhos (T18)

- **Catálogo único** em `features/shortcuts/catalog.ts`. As constantes de tecla e todas as dicas e textos de ajuda pegam as teclas dele (`{keys}`), então a folha e as dicas não se desencontram. A folha (`?` ou o comando da paleta) desenha o catálogo na ordem dele, por área.
- **Colisão (QAC-06):** uma combinação é única dentro do seu escopo, e as globais são únicas entre todos os escopos. Um teste confere isso e outro confere que cada entrada bate com o tratador real (zoom, colunas, tela inicial, abas).
- **Lista de tasks:** uma parada de Tab por linha, com ↑/↓ e Home/End, sem volta nas pontas, pulando linhas em fases recolhidas ou fora do filtro. O checkbox sai da ordem de Tab: Espaço na linha focada faz o mesmo que o clique. Com a edição de checkbox desligada, Espaço anuncia o motivo em vez de não fazer nada. `N` vai à próxima task pendente e só vale com o foco na lista.
- **Enter e clique numa task** selecionam e, em janela estreita, abrem o detalhe. O Shell lembra quem abriu um painel por programa, e Esc devolve o foco a ele.
- **`?`** aceita AltGr, abre sobre os painéis laterais da janela estreita e não abre sobre outro modal. Num campo de texto ou no editor, `?`, `N` e Espaço chegam ao campo. A folha fica abaixo da paleta na pilha e o corpo rolável recebe o primeiro foco.
- Anúncios das tasks vão para uma região `aria-live` educada (`data-tasks-live`).

### A2a: motor de sinais (lote 2, resumo)

- `triage::signals(copy: &CopyInput) -> Vec<Signal>`; cada sinal lê só as suas entradas (TRG-01). `CopyInput` vem do índice mais leituras sob demanda por `scope`.
- Cache por cópia com a chave `(identity, mtime+tamanho de tasks/summary/gates/lint)`. Uma mudança numa cópia recalcula só ela e as irmãs da mesma spec (para `diverged`).
- `TriageStats { copies_recomputed, files_read }` exposto ao teste para o contador do TEC-10.
- Leituras aprovadas pelo autor (2026-12-11): "histórico legível" = `gates.jsonl` legível e git presente; divergência pelo `content_hash` do índice; um gate aprovado cujo `head` começa com o commit da tarefa conta para ela; nota bloqueada gera o sinal de bloqueio; mudança no `STATE.md` recalcula o repositório inteiro.
- Ações na fila (T32, decisão do autor de 2026-12-11): "Marcar como visto" usa a marca da A3b; "Pular por agora" vale até surgir algo novo no item ou até o app reabrir. Critério do "pular" (T32): fica só na memória da sessão e nunca vai ao disco, então reabrir o Quire ou recarregar a webview limpa tudo. Cada linha (projeto, spec, cópia e tipo, ou a divergência da spec) guarda uma impressão dos seus sinais: numa linha comum, as chaves dos motivos em ordem, cada uma um hash do sinal inteiro (tipo, cópia, origem, detalhe e data); numa divergência, as listas de versões e a data. A linha fica em "Pulados (N)" enquanto a impressão bate; qualquer sinal novo, alterado ou resolvido daquele tipo naquela cópia a traz de volta. Outro tipo na mesma spec é outra linha e nunca fica oculto.
- Ver resolve só o sinal `changed` (`SignalKind::cleared_by_seen` no núcleo, `QueueReason.clearedBySeen` na interface). Os demais saem pelo próprio evento, e a linha diz qual ("Sai quando um gate passar.", "Sai quando as cópias ficarem iguais."). Numa linha com motivos mistos, vale o primeiro que ver não resolve. "Marcar como visto" usa o comando `mark_files_seen`, que marca só os arquivos alterados da linha pela mesma marca e o mesmo desfazer da A3b.

### B2: busca única na barra superior (lote 3, T19)

- Campo na barra superior que abre a paleta; só o ícone abaixo de 800 px da própria barra (container query, que já respeita o zoom da T31).
- **N = 3** letras ou dígitos para a paleta buscar conteúdo; `/` busca desde a primeira letra. O índice casa o último termo como prefixo, sem tabela de prefixos, então com 1 ou 2 letras vem ruído de todas as specs. Com 3, termos curtos reais (api, jwt, sql, ttl) continuam funcionando. Detalhe em `features/palette/content.ts` (`CONTENT_MIN`).
- R4 antes de abrir um trecho: mesmo comando `search`, restrito à spec e ao arquivo. Mesma cópia e seção na mesma linha, ou em exatamente uma outra linha, abre. Várias linhas é ambíguo; nenhuma, ou só noutra cópia, é "sumiu", e nunca cai para outra cópia. A paleta e a busca em tela cheia usam o mesmo `openHit`.

## TEC-10: método e orçamentos propostos

Como pede D2 das stories, o número final de cada story é fixado depois de medir a primeira versão do cálculo, antes de fechar a story. O método fica fixo desde já.

| Item | Valor |
| --- | --- |
| Máquina de referência | notebook do autor: Intel Core i5-1235U (12 threads), 32 GB, CachyOS, SSD NVMe, energia na tomada. Medições em outra máquina são marcadas como tal no journal. |
| Fixture | `synthetic_workspace` estendido: 10 repositórios × 30 specs = **300 specs**, 20 delas com duas worktrees (uma divergente), 200 tarefas e 1 000 registros de gate na maior spec |
| Build | `--release`, depois de uma execução de aquecimento descartada |
| Estatística | mediana e p95 de **20** repetições |
| Onde | teste `#[ignore]` com `--ignored --nocapture` para a latência (registrada no journal); teste normal no CI para os **contadores** |

| Medida | Início → fim | Orçamento proposto (p95) | Contador no CI |
| --- | --- | --- | --- |
| A2a abertura a frio | índice aberto → fila completa calculada | ≤ 500 ms | `copies_recomputed == 320` |
| A2a mudança em uma cópia | evento entregue à fila → fila recalculada (sem o debounce de 150 ms) | ≤ 75 ms | `copies_recomputed == 1 + irmãs da mesma spec` |
| A2a irmãs afetadas | idem, com a spec que tem duas worktrees | ≤ 75 ms | `== 2` |
| A3c `changed` no workspace | índice aberto → marcas `changed` de 300 specs | ≤ 150 ms | `files_hashed == 0` quando `mtime` e tamanho não mudaram |
| A3c abrir spec grande | clique → diff pronto (arquivo de 2 MB) | ≤ 300 ms | — |
| A4 faixa | spec aberta → faixa com R1, R2 e lint | ≤ 50 ms | `files_read <= 3` |

- **Decisão do autor (2026-12-11):** a mudança em uma cópia e as irmãs afetadas do A2a sobem de 50 para **75 ms**, medidos no p95. Motivo: na T11 uma das três execuções rodou cerca de 3× mais lenta no todo e chegou a 54,8 ms no p95 das duas worktrees; as outras ficaram abaixo de 50. Os demais orçamentos seguem como propostos; a T15 coube nos seus (150 e 300 ms).

Se a primeira medição mostrar que um orçamento está longe do real, o design é atualizado com o número medido e a nova proposta vai ao autor antes de a story fechar.

## Data Models

```rust
pub enum GateOutcome { Passed, Failed, Unknown }
pub struct GateCounts { pub passed: usize, pub failed: usize, pub unknown: usize }
pub enum GatesState { Missing, Unreadable { reason: String }, Read { runs: Vec<GateRunView>, skipped_lines: Vec<usize> } }

pub enum NoteCategory { Blocked, Review, Ci, Other }
pub enum Blockers { Clear { remark: Option<String> }, Blocked { text: String }, Unknown }
pub enum StatusTone { Done, Review, Stopped, Active, Unrecognized }

pub enum Scope { Inside(PathBuf), Outside, Broken }

pub struct CopyIdentity { pub project: String, pub spec: String, pub copy: String } // R3, sem id de linha do índice
```

## Error Handling

- Toda leitura nova devolve um estado com motivo (`Unreadable`, `Unknown`, `Outside`, `Broken`), nunca um padrão silencioso.
- Erros do armazenamento local nunca impedem o app de abrir: o estado volta vazio e a barra de status avisa.
- Erros tipados com `thiserror` no núcleo (TEC-04).

## Tech Decisions

- **TD-01:** fila de varredura como tipo puro testável com gancho de barreira, em vez de testar a thread do Tauri.
- **TD-02:** `GateOutcome` substitui `failed()`; a interface não decide resultado.
- **TD-03:** estado do usuário em dois arquivos (JSON pequeno para navegação, SQLite para "visto") ao lado do índice; esquecer = apagar o arquivo, não `DELETE` de linhas, para não deixar versão recuperável na página livre.
- **TD-04:** `scope::open_checked` confere a identidade do arquivo aberto, cobrindo a troca de destino entre verificar e abrir.
- **TD-05:** limites de layout em `window.innerWidth` (pixels CSS), sem `devicePixelRatio`.
- **TD-06:** vocabulário de estado no preset, estendido pelo `config.toml` com a mesma precedência dos outros campos do preset.
- **TD-07 Exceção de `unsafe` para a lista de acesso do estado local no Windows (A3a, USR-04; aceito pelo Rafael em 2026-12-11):** no Windows, a pasta `user-state` e o `seen.sqlite` ficam numa subpasta do perfil e herdavam a lista de acesso (ACL) da pasta de cima: se ela é legível por outros usuários, o cache também é; um arquivo que já existia mantém a lista que tinha; e os temporários (o journal do SQLite, o temporário de uma gravação) nascem com a lista herdada. O `std` não tem API de ACL, então `userstate/acl.rs` chama o Win32 (`windows-sys`) para dar à pasta e a cada arquivo uma lista protegida, com uma única entrada para o usuário que roda o app, herdada pelo que for criado dentro; se a lista não puder ser aplicada, nada é gravado (falha fechada). Descartadas: (a) recusar a pasta quando outros podem lê-la, que também exige ler a ACL, ou seja, FFI ou interpretar a saída de outra ferramenta, e ainda deixaria o usuário sem estado; (b) chamar o `icacls`, cuja saída traz nomes de conta traduzidos no idioma do sistema, que pode deixar entradas extras nos arquivos que já existiam e que depende de um processo externo e do formato do texto dele, frágil demais para uma garantia de privacidade. O `unsafe` já foi recusado três vezes: no TD-20 da v0.2 (P9, `.specs/features/quire-v0-2/spec.md:71` e `:197`), o console do CLI no Windows foi resolvido por binário auxiliar para não chamar `AttachConsole`; no TD-22 da v0.2 (A10), o `fs_kind` reconhece as classes de sistema de arquivos sem `unsafe`; e a v0.3 descartou a detecção de unidade de rede mapeada por exigir FFI (`.specs/features/quire-v0-3/spec.md:46`). O que mudou: aquelas eram conveniências, com uma alternativa segura que cumpria o critério; esta é um requisito de privacidade (USR-04, `spec.md:109`) sem alternativa segura que o cumpra. As três decisões continuam valendo, e este TD não as reescreve. Limite: `unsafe` só em `crates/quire-core/src/userstate/acl.rs`, compilado só no Windows (`#[cfg(windows)]`). O lint do workspace passa de `forbid` a `deny` só para esse módulo poder liberá-lo (um `forbid` não pode ser relaxado por módulo), e as raízes dos crates voltam a `forbid` em todo o resto: `quire-cli`, o shell do desktop e o `quire-core` fora do Windows. Cada bloco `unsafe` do módulo tem uma só operação e um comentário `SAFETY:` com a invariante que a sustenta (exigidos por `clippy::undocumented_unsafe_blocks` e `clippy::multiple_unsafe_ops_per_block`), e o `scripts/check-unsafe.sh` falha o CI se aparecer `unsafe` ou um `allow(unsafe_code)` em qualquer outro arquivo. Nenhum outro `unsafe` entra sem um TD novo. Aceito pelo Rafael em 2026-12-11, com o limite do complemento abaixo; (a) e (b) ficam registradas com os custos descritos.
  - **Complemento (2026-12-11):** o limite passa a ser garantido pelo compilador. As chamadas Win32 saíram de `userstate/acl.rs` para um crate próprio, `crates/quire-win-acl` (`publish = false`, membro do workspace), com API segura (`restrict_dir`, `restrict_file`, `access_of`, `check_owner`, `check_location`); o lint do workspace volta a `forbid` e vale em todo crate que o adota (todos menos esse), e o `quire-core` declara `#![forbid(unsafe_code)]` em qualquer sistema, sem `allow`. No crate novo o lint é `deny`, só o módulo `win` (compilado só no Windows) o libera, e `clippy::undocumented_unsafe_blocks` e `clippy::multiple_unsafe_ops_per_block` seguem `deny`; fora do Windows o crate tem só as regras puras (`policy`) e os tipos de erro. O `scripts/check-unsafe.sh` continua no CI como reserva, não como a garantia: aceita `unsafe` só em `crates/quire-win-acl/src/` e passa a exigir `forbid` no workspace e `[lints] workspace = true` nos outros pacotes. O mesmo crate agora também recusa (a A3a pedia, e a alternativa (a) acima foi adotada em parte, sem deixar de proteger): o local é recusado, sem gravar nada, quando a pasta que contém `user-state` (e o próprio `user-state`, se já existe) tem dono fora de {usuário do processo, SYSTEM, Administradores} ou uma entrada que dá a outro principal direito de criar, apagar ou renomear nomes nela ou de mudar sua lista ou seu dono, e quando um objeto dentro de `user-state` tem outro dono. As regras e os principais aceitos estão documentados no crate. Os três TDs que recusaram `unsafe` continuam valendo.
  - **Complemento (2026-12-15, v0.4.2, SKI-50):** `restrict_dir`, `restrict_file`, `check_owner` e `check_location` deram lugar a `Route::open`, `protect` e `create_file`, com o mesmo limite de `unsafe` (só o módulo `win`). `Route::open` confere o tipo da unidade antes de abrir qualquer coisa nela (só disco fixo, sob a própria letra e com listas de acesso), abre cada pasta da raiz do volume até `user-state` sem seguir redirecionamento, julga o objeto aberto e mantém todas abertas sem compartilhar a exclusão enquanto o estado está em uso, então nenhuma pode ser renomeada ou trocada. As máscaras estão em `policy`: num antepassado barram `DELETE`, `WRITE_DAC`, `WRITE_OWNER`, `FILE_WRITE_ATTRIBUTES`, `FILE_WRITE_DATA` e `FILE_DELETE_CHILD` (que alcança o elo de baixo); `FILE_ADD_SUBDIRECTORY` sozinho passa, porque a raiz da unidade do sistema o dá a todos. Permitir e negar são avaliados em ordem; uma negação só desconta uma concessão posterior quando certamente alcança a mesma conta (mesmo SID ou Todos). Entrada que não dá para avaliar recusa. As DACLs padrão de `C:\`, `C:\Users` e do perfil passam; a raiz de uma unidade de dados e uma pasta criada à mão em `C:\` são recusadas. Testado só no CI do Windows e com DACLs sintéticas: OneDrive, perfil corporativo gerenciado e segunda conta real ficam sem teste.

## Risks

| Risco | Efeito | Mitigação |
| --- | --- | --- |
| A convenção da A1a ser aprovada com mudanças | retrabalho em A1b | A1b só começa depois da aprovação; os outros itens do lote 1 não dependem dela |
| `secure_delete` não garante apagamento físico em SSD | texto antigo recuperável por perícia de disco | documentado no README; o critério é "não recuperável pelo app nem pelo SQLite" |
| `inert` no WebKitGTK | foco escapar do painel | verificar a versão do WebKitGTK; senão, armadilha de foco manual |
| Atalhos `Ctrl+B` em conflito | atalho não chega | conferir no WebKitGTK e no WebView2 antes de fixar (KBD-04) |
| Orçamentos do TEC-10 sem base | número arbitrário | medir a primeira versão e corrigir a proposta (D2) |

## Não verificado

- Nada deste design foi medido ainda; os orçamentos são propostas.
- O comportamento de `inert`, dos atalhos e das junções foi lido em documentação, não testado no WebView2 nem no Windows.
