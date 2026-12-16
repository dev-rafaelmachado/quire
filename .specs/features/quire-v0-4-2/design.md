# Design: QUIRE v0.4.2

**Spec:** `spec.md` (mesma pasta)
**Status:** em execução por lotes. Cada item acrescenta a sua seção; hoje há a da SKI-51, a parte da SKI-49 que mexe no mesmo código e a decisão da SKI-56 (TD-40).

## SKI-51: listagens e temporários dentro do escopo (ESC-01 a ESC-05)

### O problema

Conferir uma pasta pelo caminho e depois listá-la pelo caminho deixa um instante entre as duas coisas. Se a pasta vira um link nesse instante, a listagem mostra o destino. Na v0.4.1 havia ainda listagens sem conferência nenhuma: a varredura e o lint faziam o `read_dir` antes de saber onde a pasta ficava, o watcher seguia `.specs` para fora, e a remoção de um temporário usava o caminho guardado na tela.

### A regra

`scope::Dir` (`crates/quire-core/src/scope/dir.rs`) inverte a ordem: abre a pasta, prova que **a pasta aberta** está dentro da worktree, e só então lista, mede ou remove, sempre pela mesma pasta aberta.

| Sistema | Como a prova é feita |
| --- | --- |
| Linux | O caminho resolvido é percorrido desde a raiz, um nome por vez, com `openat` e `O_NOFOLLOW`. Um link posto no meio faz a abertura falhar. |
| Windows | O sistema diz onde o handle aberto está de verdade (`GetFinalPathNameByHandleW`), e isso tem de ser o caminho resolvido, dentro da raiz. A listagem e a remoção usam o handle (`crates/quire-win-acl/src/folder.rs`). |

Depois de abrir, o caminho pedido ainda precisa levar à pasta aberta. Se não leva, tenta de novo poucas vezes e desiste com `folder_changed`.

- **Link que fica no projeto (ESC-04):** `features` como link para outra pasta do mesmo projeto é seguido. Uma pasta de spec que é link para outra do mesmo projeto não vira uma segunda spec, como antes.
- **Recusa visível (ESC-03):** `folder_outside`, `folder_broken_link` ou `folder_changed`, com o caminho da pasta **no projeto**. O destino não é citado.
- **Temporários (ESC-02):** a listagem devolve, com cada nome, uma ficha da pasta e do arquivo (identidade, tamanho e data). O clique abre e prova a pasta de novo e só remove um arquivo regular, com o nome exato e a mesma ficha. Se o sistema de arquivos não identifica arquivos, o temporário não é oferecido. O que uma remoção interrompida deixou (`.removing.quire-<n>-<n>.tmp`) é listado sem ficha e nunca é removido pelo Quire (adiante, item 2).

### Todas as enumerações de diretório (ESC-05)

Levantadas com `rg -n "read_dir|WalkDir|WalkBuilder|list_open|canonicalize" crates apps`, sem testes e sem `examples/` (que não são distribuídos). "Sim" quer dizer que a pasta é aberta e provada por `scope::Dir` antes de qualquer nome ser lido.

| Enumeração | Onde | Quem usa | Passa pela verificação? |
| --- | --- | --- | --- |
| `.specs/features` de um projeto | `scan.rs`, `specs_in` | varredura do app, `quire lint` | Sim. `.specs` que é link não é seguido. |
| Pasta de spec, durante a varredura | `scan.rs`, `specs_in` (`Dir::child`) | varredura do app, `quire lint` | Sim. É aberta a partir da pasta `features` já provada. |
| Pasta de spec, ao abrir, editar, exportar e ver o histórico | `scan.rs`, `list` e `list_files` | `commands.rs`, `external.rs`, `export_view.rs`, `history.rs`, `triage/engine.rs` | Sim |
| Arquivos da pasta ao indexar | `index.rs`, `write` e `stat_files` | indexação | Sim. A pasta é provada de novo, porque pode ter mudado desde a varredura. Não lista: mede os nomes já achados. |
| Arquivos da spec no lint | `lint/mod.rs`, `SpecInput::read` | painel de problemas, fila, `quire lint` | Sim |
| Estado de `features` e das specs no watcher | `watch.rs`, `snapshot` | watcher, no início, a cada evento e, no polling, a cada intervalo | Sim |
| Specs vizinhas, para dizer onde fica a spec que uma tarefa cita | `context.rs`, `folder_of` | "Copiar contexto" (SKI-44) | Sim. Só os nomes das pastas são lidos, e um link para fora não conta como spec desta cópia. |
| Temporários deixados na spec | `write.rs`, `orphan_temps` e `remove_orphan_temp` | aviso de temporários | Sim, na listagem e de novo no clique |
| Observação do sistema (`notify`, só a nativa) | `watch.rs`, `SpecWatcher::start` | watcher | Em parte. O `notify` recebe caminhos e enumera por conta própria, sem seguir links. Cada alvo é conferido antes e depois de ligado, e o que leva para fora é desligado e aparece na barra de status. O conteúdo das specs vem só de `snapshot`. O polling não usa o `notify`: é o próprio `snapshot`, repetido a cada intervalo. |
| Pastas de busca e o que há nelas até achar projetos | `scan.rs`, `walk` (`WalkBuilder`, `follow_links(false)`) | varredura do app, `quire lint` | Não se aplica: ainda não há projeto. O escopo aqui é a pasta que a pessoa configurou ou passou ao comando. Links não são seguidos, `.specs` é pulado e nenhum nome vai para a saída, só o dos projetos. |
| A pasta de busca em si | `scan.rs`, `check_scan_path` | varredura, Preferências, fila | Não se aplica: só testa se dá para ler e descarta a lista |
| Pasta do estado local | `quire-win-acl/src/route.rs` (`narrow`), `userstate/navigation.rs` (`remove_temps`), `state.rs` (`check_index_path`) | app | Não se aplica: é a pasta do Quire, nunca a de um projeto. A proteção dela é a da SKI-50. |

Os demais usos de `canonicalize` comparam ou resolvem um caminho e não listam nada: `git.rs`, `history.rs`, `reference_index.rs`, `fs_kind.rs`, `write.rs`, `lint_view.rs`, `resume_view.rs`, `live.rs`, `cli.rs`, `state.rs` e, no `quire-cli`, `lib.rs` e `lint.rs`. A leitura de um arquivo passa por `scope::read`, da v0.4 (SCP).

### A âncora

Tudo é medido contra a raiz da worktree, resolvida uma vez por operação. Essa raiz é de confiança: vem da pasta de busca, do índice ou do `git worktree list`. O watcher confere também se a raiz guardada ainda resolve para ela mesma, porque vive muito mais do que uma operação.

### O que continua possível

A proteção não é absoluta. O que resta, e por quê:

1. **Pasta movida depois de aberta.** Se a pasta provada é movida para fora enquanto está aberta, a listagem mostra o que ela tinha. É a mesma pasta, não um destino escolhido por um link.
2. **Remoção no Linux e no macOS.** Não há remoção por arquivo aberto, só por nome dentro da pasta aberta. Por isso o temporário primeiro ganha um nome novo e aleatório, com um `rename` que nunca substitui (`RENAME_NOREPLACE`, `RENAME_EXCL`), é conferido de novo por esse nome e só então é removido. O que tiver tomado o lugar dele depois da primeira conferência volta ao nome original, e a remoção é recusada. Se o nome original já foi ocupado, nada é apagado: a entrada fica com o nome novo, e o erro diz qual é. Restam três pontos, e o primeiro ainda não foi aceito:
   - **O intervalo final.** Entre a segunda conferência e a remoção há um instante sem verificação. **Decisão pendente:** cabe ao Alfred, depois de nova revisão do Cipher.
     - O que pode ser atingido: um arquivo ou link da mesma pasta que alguém ponha sob o nome aleatório nesse instante. Essa entrada é removida no lugar do temporário.
     - Quem conseguiria: um programa com permissão de escrita nessa pasta, que a liste depois do `rename`, veja o nome aleatório e faça a troca antes da remoção. O nome não pode ser adivinhado antes.
     - O que nunca é atingido: nada fora da pasta; o destino de um link (só o link é removido); uma pasta; uma entrada com outro nome, inclusive a que tenha ocupado o nome original.
   - **O que fica com o nome novo.** Uma queda no meio, ou uma entrada que não pôde voltar ao nome original, deixa `.removing.quire-<n>-<n>.tmp` na pasta, e pode ser um arquivo da pessoa. O nome não diz o que era, então o item é só recuperável: o aviso o lista sem ficha e sem Remover, com um texto próprio que orienta a pessoa a conferir e renomear ou apagar por conta própria. `Dir::remove` recusa esse nome em qualquer sistema, com qualquer ficha. Vale para arquivo, pasta ou link, e também quando o sistema de arquivos não identifica o item. O temporário de um salvamento em um arquivo chamado exatamente `removing` teria o mesmo nome e recebe o mesmo tratamento.
   - Um sistema de arquivos sem esse `rename` (o NFS, por exemplo) e os outros Unix recusam a remoção; o temporário continua lá para ser apagado por fora do Quire.

   No Windows a remoção é pelo handle do próprio arquivo.
3. **Início da observação, só no modo nativo.** O `notify` só aceita caminhos. Uma pasta trocada e destrocada entre as duas conferências deixa uma observação do lugar errado até o watcher reiniciar: a tela pode ficar desatualizada, porque as mudanças de dentro do projeto não são vistas, ou o projeto pode ser relido à toa, por mudanças na pasta de fora. Nenhum nome de fora chega a uma saída: os eventos só dizem qual projeto olhar, o que é lido vem de `snapshot`, e o motivo de uma observação que falhou é guardado sem os caminhos que o `notify` põe no erro. Os caminhos passam pela memória do processo (na fila de eventos e nas tabelas do `notify`); o registro deles, usado nas mensagens dos testes, só existe em compilação de desenvolvimento. Esse resto foi aceito pelo Alfred na v0.4.2.

   No polling isso não existe. O Quire lê as pastas ele mesmo a cada intervalo, com `snapshot`: a raiz é resolvida uma vez por leitura, tem de ser a do índice, e o que é listado foi aberto nesse caminho sem passar por link. Uma pasta trocada por um link depois do início, ou no meio de uma leitura, é recusada e nada de fora é listado. Antes, o polling do `notify` reabria a pasta pelo caminho a cada intervalo e a enumerava fora do projeto. Restam dois pontos:
   - Uma raiz apagada e criada de novo no mesmo caminho (`git worktree remove` e `add`) é lida como a raiz: é uma pasta comum, e a varredura do app também a leria. Só um link é recusado.
   - No macOS e em outros Unix que não o Linux, a abertura sem links começa na raiz. Uma pasta acima dela trocada por um link e destrocada no instante da abertura não é percebida.
4. **A raiz trocada por um link.** Fora do watcher, uma raiz de projeto ou de worktree que vira link entre duas operações é resolvida de novo e passa a ser a pasta nova. O mesmo vale para uma pasta comum trocada durante a busca de projetos.
5. **Existência de uma pasta fora do projeto.** Para uma entrada de `features` que leva para fora, a varredura pergunta ao sistema se o destino é uma pasta, para não acusar um link para arquivo. Nada do destino é listado nem mostrado.

Quem consegue fazer essas trocas já escreve na pasta do projeto com a conta da pessoa. A verificação existe para que um repositório recebido de terceiros não leve o Quire para fora dele, não para conter um programa hostil na mesma conta.

### Testes

| Critério | Testes |
| --- | --- |
| ESC-01 e ESC-03 | `esc_01_*` e `esc_01_esc_03_*` em `scope/dir.rs` e `scope/routes.rs` (varredura, índice, listagem, lint e watcher, com troca no meio); `esc_01_*` e `esc_03_*` em `watch.rs` (pasta de fora observada na janela: nenhum nome sai; no polling, pasta trocada por link depois do início e no meio de uma leitura: nada de fora é listado, conferido pelas pastas abertas e, no Linux, pelo inotify); `tests/lint.rs` do `quire-cli`; `WorkspaceStatus.test.tsx` |
| ESC-02 | `esc_02_*` em `scope/dir.rs` e `scope/routes.rs`, com um temporário de mesmo nome no destino externo que precisa continuar lá; as trocas em cada passo da remoção (arquivo, pasta e links), só no Linux e no macOS, em `scope/dir.rs` e `write.rs`; o item separado que só pode ser recuperado, em `scope/dir.rs`, `write.rs`, `src-tauri/src/main.rs` e `OrphanNotice.test.tsx` |
| ESC-01 no "Copiar contexto" | `esc_01_ctx_07_*` em `scope/routes.rs` e `ctx_07_*` em `tests/context.rs` |
| ESC-04 | `esc_04_*` em `scope/dir.rs` e `scope/routes.rs` |

Os de `scope/` rodam nos dois sistemas: link simbólico no Linux, junção no Windows.

No Windows, a raiz de um projeto não pode ser renomeada enquanto a sua `.specs` é observada: a observação mantém a pasta aberta, e o sistema recusa renomear uma pasta com algo aberto dentro dela. Por isso o teste do app (`main.rs`) prova essa recusa e troca a raiz em outro momento, quando a `.specs` já foi recusada e só a raiz está aberta.

## SKI-49: lint em linguagem comum e arquivo especial (MSG-03, MSG-04)

- **Motivo em palavras (MSG-03):** o texto do `quire lint` e o painel dizem por que o link ou a referência não funciona. O código (`outside_repo` e os outros) continua em `params.reason` no `--format json`, porque scripts dependem dele. Um alvo que existe, mas é pasta ou arquivo especial, ganhou o código `not_a_file`; antes era dado como ausente.
- **Arquivo especial (MSG-04):** pipe, socket e dispositivo nunca são abertos para leitura. A spec continua na lista e diz que o arquivo não foi lido; o `quire lint` sai com 3 e usa o motivo `special-file` em `skipped`. O Windows não tem arquivo desse tipo, então o teste é só do Linux.

## SKI-56: Git e pastas dos comandos de console

**Git só dentro das pastas dadas.** `quire lint`, `quire status` e `quire mcp` não executam `git`. Eles leem como texto poucos arquivos do `.git` (`git/files.rs`), um nome por vez e sem seguir link, e só quando o `.git` está provado dentro das pastas dadas. Um caminho escrito nesses arquivos é julgado primeiro como texto: se sai das pastas, ou tem forma de rede ou de dispositivo, o sistema nem é perguntado sobre ele. Fora disso, o projeto tem o nome da sua pasta e o estado diz `git-not-followed`.

**A pasta é a mesma do início (MCP-03).** O `quire mcp` e o `quire status` guardam a identidade de cada pasta dada (`scope/pin.rs`) e a comparam a cada abertura e no fim da leitura. Outra pasta com o mesmo nome recusa a chamada inteira, sem resultado e sem diagnóstico, mesmo quando a troca já foi desfeita.

O que continua possível:

- Submódulo, worktree ligada cujo repositório principal está fora das pastas dadas, e subpasta de um repositório ficam sem branch e com o nome da própria pasta.
- A procura por `.specs` e as perguntas "este arquivo existe?" vão pelo caminho. Uma troca desfeita no meio delas pode esconder uma spec ou dar um arquivo como ausente; nenhum texto da outra pasta é lido.
- Um `--config` guardado dentro de uma das pastas dadas é lido pelo caminho, sem a conferência de identidade.
- **Volume que não identifica as pastas (pendência da v0.5.0).** A comparação vale quando o volume dá a cada pasta uma identidade própria. Se não dá identidade nenhuma, as duas leituras ficam "sem identidade", contam como iguais e outra pasta posta no mesmo caminho não é percebida: só um caminho que deixou de levar a uma pasta é recusado. No Windows, a identidade usada tem 64 bits, e nem todo volume garante que ela seja única (ReFS, FAT e pastas de rede não foram testados). O que foi comprovado são os volumes do CI de Linux e de Windows. Na v0.5.0, decidir entre recusar a pasta de identidade indeterminada e usar uma identidade mais longa.
- O destino de um link dentro da spec é resolvido, e nunca lido, para dizer que sai do projeto. No Windows, um link para um endereço de rede pode gerar uma consulta a ele. É a mesma regra do app.

| Critério | Testes |
| --- | --- |
| Git só dentro das pastas | `git/files.rs`, com destaque para `nothing_out_of_the_folders_is_asked_for` e `nothing_above_the_folder_given_is_asked_for`; `tests/state/git.rs` do `quire-cli`; `linked_rules_are_not_looked_at_by_the_console_commands` em `scan.rs` |
| A mesma pasta do início | `scope/pin.rs`; `the_status_never_tells_of_*` e `the_lint_never_tells_of_*` em `mcp.rs`, com a troca em cada momento da leitura; `another_folder_with_the_name_of_the_root_is_refused` em `tests/state/mcp.rs` |

## Tech Decisions

- **TD-40 Protocolo MCP escrito sobre `serde_json`, sem o `rmcp` (SKI-56, MCP-01 a MCP-06):** o `quire mcp` precisa de quatro métodos (`initialize`, `ping`, `tools/list`, `tools/call`) de JSON-RPC 2.0, uma mensagem por linha, sobre a entrada e a saída padrão. O SDK oficial em Rust foi avaliado e não entra. Medido com o `rmcp` 3.14.0 (Apache-2.0, MSRV 1.88), `default-features = false`, features `server` e `transport-io`: 63 crates na árvore, cerca de 44 que o `quire-cli` não tem e 13 novos no workspace; liga `tokio/net` (`mio`, `socket2`) sempre, ou seja, código de socket dentro do binário que promete não usar rede; a leitura padrão da entrada não limita o tamanho da linha, e o limite (doc 09) teria de ser escrito por nós de qualquer forma; um servidor mínimo só com ele dá 1.685.872 bytes em release, contra 5.843.320 do `quire-cli` inteiro antes da mudança. A versão própria (`crates/quire-cli/src/mcp.rs`) é síncrona, não acrescenta dependência, lê no máximo 1 MiB por mensagem, recusa resultado acima de 4 MiB e continua depois de uma mensagem inválida. Custo aceito: acompanhar o protocolo à mão. Responde às versões 2024-11-05, 2025-03-26, 2025-06-18 e 2025-11-25; um cliente que só fale uma versão posterior, sem `initialize`, recebe "method not found" e não conecta. Reavaliar o `rmcp` se o servidor passar a precisar de recursos, notificações, tarefas longas ou outro transporte, ou se o SDK deixar de exigir `tokio/net` no modo stdio.
