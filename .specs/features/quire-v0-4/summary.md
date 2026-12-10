# QUIRE v0.4 — Triagem

**Status:** lote 1 em execução (backlog do autor de 2026-12-10) · 0 de 5 fases completas · branch `feat/v0-4` · 1/28 tarefas
**Spec:** `spec.md` · **Design:** `design.md` · **Tarefas:** `tasks.md` · **Idioma:** pt-BR

## Em uma frase

Abrir o Quire e ver, entre projetos e cópias, qual spec precisa do autor e por quê (gate falho, revisão esperada, bloqueio, cópias divergentes, mudança desde a última leitura), com o estado calculado no núcleo a partir de uma convenção escrita, num app que cabe de 960 px a ultrawide e anda pelo teclado.

<!-- progress:start -->
| Fase | Repositório | Tarefas |
|---|---|---|
| 1: Lote 1, habilitadores | quire | 1/10 |
| 2: Lote 2, núcleo da triagem | quire | 0/5 |
| 3: Lote 3, Should | quire | 0/8 |
| 4: Lote 4, Could | quire | 0/3 |
| 5: Fechamento | quire | 0/2 |
| **Total** | | **1/28** |
<!-- progress:end -->

## Onde parou

- **Fase / tarefa:** Fase 1, T2 (A1b), T3 (C2), T4 (C1), T5 (C4a), T6 (A3a), T7 (B6a) e T8 (B6b) com gate verde, aguardando revisão visual
- **Concluídas:** T1
- **Em andamento:** T2 a T8 (revisão visual; matiz do `--err` aguardando a Iris)
- **Próximo passo:** T9 (B7)
- **Bloqueios:** nenhum
- **Arquivos sem commit:** nenhum
- **Branch / worktree:** `feat/v0-4`, criada do `a4b00d6` da `feat/v0-3`

## Decisões do autor

Aprovadas em 2026-12-10, todas sem mudança:

1. Convenção "Estado e atenção" (`docs/spec-format.md`). "Testes não rodados" e "fechamento pendente" ficam em `other`; sem categoria `unverified` nesta versão.
2. Método e orçamentos do TEC-10 (`design.md`). Cada número volta para aprovação se a primeira medição o mudar.
3. Limites do B7: coluna direita vira painel abaixo de 1100 px, sidebar vira gaveta abaixo de 800 px.
4. A3a: 64 MB no total para as bases de diff e 2 MB por arquivo.

## Pendências herdadas da v0.3

- **Cópia padrão com conteúdo igual (reconferência da Iris, ACME-142):** o chip de branch de uma spec mostra a cópia de um worktree de outra branch quando as duas cópias têm o mesmo conteúdo. A regra do DUP-04 abre a cópia de mtime mais recente, e `git worktree add` grava os arquivos com a hora da criação, então o worktree vence mesmo sem mudança nenhuma. Proposta para o autor decidir: entre cópias de mesmo `contentHash`, preferir a cópia principal do repositório; a mais recente continua vencendo quando o conteúdo difere. Muda o DUP-04 da v0.1 (decisão A3), por isso não entrou na v0.3.

## Pendências da release v0.3.0

Publicada em 2026-12-10 com ressalva (decisão do autor, opção "publicar com aviso"):

- **MSI num Windows real:** o instalador foi conferido pelo CI, pela inspeção do conteúdo e por instalação silenciosa no Wine; abrir o app, escolher cópia e exportar sem rede não foram feitos no Windows. Testar antes da v0.4 (entra na T28).
- **Defeitos conhecidos (notas da release):** linha de tabela partida entre páginas no PDF; o sumário mantém a seção anterior depois de um salto por chip; a tela de falha da aba (`TabBoundary`) sem conferência à mão.

## Journal

- 2026-12-10 · dev · Branch `feat/v0-4` criada do `a4b00d6` da `feat/v0-3`. Spec, design e tarefas escritos a partir das user stories v2.
- 2026-12-10 · dev · T1: inventário generalizado sobre as specs do Quire e um corpus privado no formato `exban`, lido localmente. No corpus privado as notas de tarefa são raras (6 em 1352 tarefas), o estado vem do `Status` e dos gates, e 29 de 52 resumos não têm `Bloqueios` (daí o estado "desconhecido"). Doze resumos escrevem "nenhum" seguido de observação: virou a regra "sem bloqueio com observação". A regra de "concluído" perdia plurais e "revisado pelo"; corrigida antes das contagens.
- 2026-12-10 · autor · Convenção A1a, TEC-10, limites do B7 e orçamento do A3a aprovados sem mudança. T1 concluída; T2 liberada.
- 2026-12-10 · dev · T3: o resultado do gate (aprovado, falho, desconhecido) é calculado no núcleo ao ler cada linha, e a ordem R2 também. A interface perdeu `isFail` e as comparações com `status`; um teste de contrato impede que voltem. `get_gates` agora separa arquivo ausente de arquivo ilegível. Sem biblioteca de datas no workspace, o RFC 3339 é lido por um parser pequeno com testes de datas inválidas.
- 2026-12-10 · dev · T2: categoria da nota, tom do `Status` e `Bloqueios` calculados no núcleo a partir do vocabulário do preset, estendível em `[presets.<p>.state]` e `[projects.<p>.state]` (o escopo mais específico vence; entradas inválidas viram aviso). A interface perdeu as regex de status. Frases casam por palavra inteira, então "ci" não casa dentro de "decisão". O exemplo de `Status` em `spec-format.md` contradizia a regra e foi corrigido. Pela regra aprovada, "nenhum bloqueio" lê como bloqueio; quem quiser o contrário acrescenta a frase em `blockers.none`.
- 2026-12-10 · dev · T4: a fila de varredura virou `ScanQueue` no núcleo; "repetir ou parar" e o fim do `running` acontecem na mesma seção do mutex. O teste de barreira do lado de depois do `finish` falha no formato antigo (decisão num lock, `running` limpo noutro: o pedido recebe `Queued` e se perde) e passa no novo. Falha de rodada, pânico da thread ou watcher que não inicia vão para `WatchStatus.error` (`{code, message}` em vez do `Option<String>` do design, para a barra traduzir o motivo); a rodada seguinte bem-sucedida limpa. Medições nesta máquina (Linux, inotify, debounce 150 ms): gravação até o callback do watcher 150 ms nativo e 150 a 550 ms em polling de 400 ms (cabe em um intervalo mais o debounce, sem regressão); callback até `spec://changed` 44 a 55 ms; gravação até a lista atualizada 211 ms. Achado: o `PollWatcher` do notify 8.2 compara a hora de gravação em segundos inteiros, então duas gravações no mesmo segundo com um polling entre elas perdem a segunda até a próxima mudança. Fica registrado; mudar exige ligar a comparação de conteúdo no polling.
- 2026-12-10 · dev · T5: `scope.rs` decide onde um caminho leva (dentro, fora da worktree, link quebrado, ausente) e `open_checked` abre o caminho resolvido e confere a identidade do arquivo aberto (`same-file`: `dev`/`ino` no Unix, índice do arquivo no Windows) contra o que o caminho resolve depois; se mudou, verifica de novo, até três vezes. Passam por ele: a listagem do scan, `read_known` (e com ele leitura, JSONL, edição e imagens do export), cabeçalho e `summary.md` do detalhe, as referências (`file:line`, links), o índice, o lint e as gravações (guarda `Within` nos dois pontos de checagem; erro novo `write_outside_worktree`). Desvio do design: `Scope` ganhou `Missing`, para um arquivo comum apagado não virar "link quebrado". Arquivos excluídos aparecem na aba "outros" com o estado e nunca são abertos; um nome excluído não oferece "Criar". Efeitos: um arquivo de spec que é link para fora da worktree deixa de ser lido pelo app e pelo `quire lint`; uma pasta de spec que é link para fora fica sem arquivos. O destino de export continua livre (o usuário escolhe no diálogo).
- 2026-12-10 · dev · T6: `userstate` no núcleo com `navigation.json` (temporário oculto, `fsync`, `rename`) e `seen.sqlite` (`secure_delete=ON`, `journal_mode=DELETE`, `synchronous=FULL`), em `<pasta do índice>/user-state/`, `0700`/`0600` no Unix. Base só até 2 MB por arquivo e 64 MB no total; ao estourar, as bases de `seen_at` mais antigo viram `NULL` e a marca fica. A primeira varredura tem `mark_first_seen`, só com hashes. Esquecer grava um marcador antes de apagar journal e banco; um esquecer interrompido em qualquer etapa termina no próximo `open`, e o teste confere que nenhum arquivo da pasta guarda o texto antigo. Disco cheio simulado com `max_page_count`: a transação não comita, a base anterior fica e o erro cita só arquivo e identidade. Aviso na barra por um evento próprio, `user-state://status`, porque o `WatchStatus` é refeito a cada rodada do watcher. Interruptor `remember_seen` no `config.toml` (gravado só quando desligado). Achado: remover uma chave da raiz cujo seguinte é uma subtabela perdia o comentário acima dela; `remove_keeping_comments` agora leva o comentário para a próxima chave de valor ou para o cabeçalho da primeira subtabela. Os comandos `get_navigation`/`set_navigation` ficam prontos para o A2/A3b; nada grava marcas ainda.
- 2026-12-10 · dev · T7: `--line-strong` escuro `#6b7480` e claro `#7a828d` (mínimo 3,26:1 e 3,27:1, ambos sobre `--acc-bg`); `tokens.test` ganhou a lista `CONTROL` (borda sobre os quatro fundos e a seleção, foco `--acc` sobre os quatro fundos). Achado: no WebKitGTK o `select` nativo é um botão cinza cheio que ignora borda e fundo, e o checkbox nativo tem borda própria; os dois passaram a ser desenhados pelo app (`appearance: none`, seta e ✓ em SVG por tema). VIS-04 virou regra de código: `ui/sizes.test.ts` falha com `text-[<12px]` sem `font-medium`/`font-semibold` e com `IconButton` abaixo de `size-6`. 41 textos corridos subiram para 12 px; a coluna de estado na sidebar foi de 74 para 84 px para caber "Em andamento". O chip de ID no texto mantém 18 px na linha e ganha área de clique de 24 px por pseudo-elemento. Gancho de captura `?prefs=local` (só em desenvolvimento) rola até o Estado local com `scrollWithin`, porque o `layout.test` proíbe `scrollIntoView`. Capturas em `v0-4-review/T7` (e a T6 em `v0-4-review/T6`).
- 2026-12-10 · dev · T8: `--err`/`--err-bg` escuro `#f07a7a`/`#2e1517` e claro `#b42828`/`#fbe5e5` (mínimo 6,05:1 e 5,33:1 sobre os quatro fundos; matiz proposto, aguardando a Iris). Passam a usar o token, sempre com ✕ ou ⊗ e palavra: gate falho (chip, ícone, linhas de falha da saída), sinal `*fail*` das lições, problema de lint com severidade erro (no badge, erros em vermelho e avisos em laranja) e falha ao salvar, num componente `SaveFailure` ("Falha ao salvar" + motivo) na barra do editor e no diálogo de fechar. O diálogo de conflito ficou em `--warn`: o erro dele mistura leitura do disco e gravação. `err.test.tsx` cobre ERR-02 e ERR-04 (falho e "espera pessoa" diferem por ícone e palavra; nota bloqueada segue `--warn`). Guia de design e comentário do `tokens.css` documentam o token e a exceção ao azul e laranja (diffs nunca usam `--err`). Gancho `?demo=savefail|unsavedfail` (só em desenvolvimento, em memória). Capturas em `v0-4-review/T8`; a tela que junta falho e "espera pessoa" chega com a fila (A2).
- 2026-12-10 · revisão · Pré-revisão visual do lote 1 pela Iris (`revisao-v0-4-lote1.md`): T3, T5, T6, T7 e T8 aprovadas; T4 sem superfície visual; T2 parcial.
- 2026-12-10 · autor · A nota de revisão continua azul: azul para "espera pessoa", laranja só para problema. ERR-02, `design.md` e `docs/design/README.md` registram a exceção; nota de revisão e chip de requisito diferem por ícone e palavra (`state.test.tsx`).
- 2026-12-10 · dev · Ajustes da pré-revisão: o status "não reconhecido" ganhou o ícone `?` (o mesmo do gate desconhecido); contadores concordam com o número ("1 aprovado", "1 falho", "1 erro e 1 aviso", "1 arquivo diverge", "0 de 1 tarefa"), e zero vai para o plural em português (o CLDR põe 0 em "one"). Gancho `?demo=scanfail|scanpanic|storagefull` (só em desenvolvimento, em memória) para a Iris ver o erro na barra de status. O título espremido a 960 px foi para a T17; o excesso de abas, para a T9/T10; as sugestões leves de T5 e T6, para a T23.
- 2026-12-10 · dev · T9 e T10 em paralelo, cada uma numa worktree, integradas na `feat/v0-4` sem conflito de texto. T9: abaixo de 1100 px a coluna direita vira painel sobreposto e abaixo de 800 px a sidebar vira gaveta (`role="dialog"`, `aria-modal`, fundo `inert`, Esc devolve o foco); nenhuma coluna sai da árvore, então o editor não remonta. Atalhos `Ctrl+B` e `Ctrl+Shift+B` (não `Ctrl+Alt+B`, por causa do AltGr). Só o clique explícito grava, em `navigation.json`, no campo novo `layout`; "Esquecer o estado" limpa. Os diálogos do app saíram da coluna central para um slot próprio do `Shell`, senão um aviso aberto da gaveta cairia no fundo `inert`. T10: `useRovingFocus` (uma parada de Tab por grupo, setas, Home e End), `Segmented` virou grupo de rádio, abas com `Ctrl+1…5` e `Ctrl+[`/`Ctrl+]` (só Ctrl puro; fora de campos de texto para os colchetes), troca cancelada pelo aviso de não salvo devolve a seleção e o foco (`confirmLeave`). Abas que não cabem ganham o botão "+n" com menu das abas fora da vista. Achado: a largura mínima da janela (960 no `tauri.conf.json`) é em pixels lógicos, que são os mesmos pixels CSS, e o app não tem zoom; então hoje a janela nunca fica abaixo de 960 px CSS e a gaveta (abaixo de 800) não aparece. A conta do design ("960 px a 150% dá 640 px") supõe 960 pixels físicos. Precisa de decisão: baixar a largura mínima ou ligar o zoom do app; as capturas de 799 a 801 px usaram uma build só de captura com largura mínima 600. Gancho `?click=<seletor>` (só em desenvolvimento) abre painel, gaveta ou menu para as capturas; os ganchos agora iniciam uma vez por página (o StrictMode chamava duas vezes e o segundo clique fechava o painel).
