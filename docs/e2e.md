# Roteiros E2E

A v0.1 (leitura) vem primeiro; a v0.2 (escrita, conflito, busca e palette) está em "v0.2", no fim.

## v0.1

Roteiro manual sobre o workspace sintético (`fixtures/`), cobrindo os critérios P1 da spec (`.specs/features/quire-v0-1/spec.md`). A coluna **Auto** indica o que também é coberto por testes automáticos (`cargo test --workspace`, `pnpm -r test`); o resto precisa de olho humano na janela real.

### Preparação

```bash
pnpm install
scripts/make-fixtures.sh                     # recria fixtures/workspace do zero (idempotente)
rm -f /tmp/quire-e2e.sqlite
QUIRE_CONFIG="$PWD/fixtures/quire.toml" QUIRE_INDEX=/tmp/quire-e2e.sqlite pnpm --filter desktop tauri dev
```

O workspace tem dois projetos fictícios: `acme_gateway` (com origin, uma worktree idêntica dentro do scan path e uma divergente em `fixtures/workspace/external/`, fora dele) e `acme_billing` (sem origin), além de pastas `.specs` de isca dentro de `node_modules`, `target` e `dist`.

Para o CLI, use o binário gerado pelo `tauri dev` (`target/debug/quire`) com as mesmas variáveis `QUIRE_CONFIG` e `QUIRE_INDEX`.

### Descoberta, projetos e índice

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 1 | DSC-01, DSC-02 | Abrir o app com o índice vazio | Sidebar com `acme_billing` (3 specs) e `acme_gateway` (3 specs); nenhuma spec `decoy-*` | sim |
| 2 | DSC-03 | Ver as instâncias de `acme-170-rate-limit` | 3 cópias, inclusive a da worktree em `external/`, fora do scan path | sim |
| 3 | DSC-04 | Observar o rodapé da sidebar durante a primeira varredura | "Varrendo…" / "Indexando x de y" e depois "Varredura concluída"; a lista aparece sem travar a janela | sim |
| 4 | DSC-05 | Em Preferências, adicionar `/caminho/inexistente` e salvar | A pasta aparece com o motivo; o rodapé também mostra o erro; as specs das outras pastas continuam lá | sim |
| 5 | DUP-01 | Ver os nomes dos projetos | `acme_gateway` (do origin) e `acme_billing` (da pasta); as três cópias do gateway num só projeto | sim |
| 6 | DUP-02, DUP-03 | Ver `ACME-142` e `ACME-170` na sidebar | ACME-142 sem badge (cópias idênticas); ACME-170 com o badge de 2 versões (3 cópias, 2 conteúdos); o seletor diz "2 versões entre 3 cópias" | sim |
| 7 | DUP-04, DEF-02 | Abrir `ACME-170` | Abre a cópia mais recente (worktree externa, branch `feat/acme-170-rate-limit`), porque a cópia principal tem outro conteúdo | sim |
| 7a | DUP-04, DEF-01, DEF-04 | Com o app fechado, `touch fixtures/workspace/projects/.worktrees/acme-142/acme_gateway/.specs/features/acme-142-service-tokens/spec.md`; abrir o app e, depois da varredura, abrir `ACME-142` pela sidebar, pela palette e com `quire open ACME-142` | As cópias são iguais: abre sempre a principal (branch `main`), embora a worktree seja mais nova | sim (`tests/default_copy.rs`) |
| 7b | DUP-04, DEF-02 | Fechar o app; `printf '\nDo agente.\n' >> fixtures/workspace/projects/.worktrees/acme-142/acme_gateway/.specs/features/acme-142-service-tokens/spec.md`; abrir o app e, depois da varredura, abrir `ACME-142` pela sidebar; no fim, `scripts/make-fixtures.sh` de novo | O conteúdo agora difere: abre a worktree (branch `feat/acme-142-service-tokens`), com o badge de 2 versões | sim (`tests/default_copy.rs`) |
| 8 | DUP-05 | Clicar no selo de instância no topo | Popover com branch, tipo, caminho, "modificada há…" e estado (aberta, diverge, idêntica) | sim |
| 9 | DUP-04 | Escolher outra cópia e "Abrir esta"; trocar de spec e voltar | A aba atual se mantém; ao voltar, a cópia escolhida continua | sim |
| 10 | DUP-06 | Ver o topo com uma spec aberta | Branch e worktree da cópia exibida | sim |
| 11 | IDX-01 | Fechar o app, apagar `/tmp/quire-e2e.sqlite*`, abrir de novo | Mesma lista depois da varredura | sim |
| 12 | IDX-02, IDX-03 | Abrir o app de novo sem mudar nada | A lista aparece imediatamente, a partir do cache (medido: 300 specs em ~2 ms) | sim |
| 13 | PST-01 | Abrir Preferências com o `config.toml` sem preset para um projeto | O projeto usa `generic`; o índice registra a sugestão do `sdd` | sim |
| 14 | PST-02 | Trocar o preset de `acme_billing` para `generic` e salvar | Sem reiniciar, as abas e o progresso passam a seguir o `generic` | sim |
| 15 | PST-03 | Abrir `design.md` (não é tasks) e `payload.json` | Nenhum erro; markdown e JSON exibidos normalmente | sim |

### Leitura

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 16 | VIW-01 | Abrir `ACME-142` e depois `ACME-170` | ACME-142: 7 abas e "outros 2"; ACME-170 (parcial): só spec, design e tasks | sim |
| 17 | VIW-02, VIW-04 | Ler `spec.md` e `design.md` | Tabelas, listas de tarefas, links, código realçado e o diagrama ASCII alinhado | parcial |
| 18 | VIW-03 | Abrir `design.md` | Diagrama Mermaid desenhado; um bloco inválido (página de medição do spike) mostra o código e o erro sem quebrar a página | parcial |
| 19 | VIW-05 | Rolar o `spec.md`; clicar em "Casos de borda" no outline | A seção visível fica destacada; o clique rola até ela | parcial |
| 20 | VIW-06 | Recolher "Histórias de usuário" | O conteúdo some até expandir de novo | sim |
| 21 | VIW-07 | Ver a faixa de metadados; clicar em `ACME-142 ↗` | Chips do Status e Idioma; o link abre no navegador do sistema | parcial |
| 22 | VIW-08 | Aba "outros": `notes.md` e `payload.json` | Markdown e JSON realçado; arquivo binário mostraria aviso | sim |

### Tasks, gates e lessons

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 23 | TSK-01 | Aba tasks de `ACME-142` | 3 fases com x/y, barra e estado; a Fase 2 aberta | sim |
| 24 | TSK-02 | Ver a Fase 2 | Cadeias `T4 › T5` e `T4 › T6` em chips coloridos | sim |
| 25 | TSK-03 | Ver as linhas | Estado, id, título, IDs de requisito e hash curto | sim |
| 26 | TSK-04 | Clicar em T6 | Painel com onde, depende de, requirement, pronto quando, testes e gate | sim |
| 27 | TSK-05 | Tentar marcar um checkbox | Não marca; aviso "Quem marca é o agente" | sim |
| 28 | LOG-01 | Aba gates de `BILL-31` | Tabela da mais recente para a mais antiga; filtros de nível e status; "3 execuções · 2 aprovados · 1 falhos · 0 desconhecidos" | sim |
| 29 | LOG-02 | Ver a execução com falha | `tail`, exit 101 e cwd | sim |
| 30 | LOG-03 | Aba lessons de `ACME-142` | Sinal, escopo, texto e fonte | sim |
| 31 | LOG-04 | Aba gates de `BILL-31` | Aviso de 2 linhas ignoradas (linhas 2 e 5) | sim |

### Ao vivo

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 32 | WAT-01 | Com a aba tasks de `ACME-142` aberta, marcar `T6` no `tasks.md` da cópia exibida num editor | Em menos de 2 s: 8/8, Fase 2 completa (medido ~0,2 s) | sim |
| 33 | WAT-01 | Criar `.specs/features/acme-300-nova/spec.md` (pasta e arquivo de uma vez) e depois apagar a pasta | A spec aparece e some da lista | sim |
| 34 | WAT-02 | Rolar até o meio do `spec.md`, recolher uma seção e editar o arquivo por fora | Aba, seção recolhida e posição de rolagem mantidas | parcial |
| 35 | WAT-03 | Em `[watch.paths]`, forçar `poll` para a pasta das fixtures, salvar uma edição | Rodapé com "polling a cada 3 s"; a mudança aparece dentro do intervalo | parcial |
| 36 | WAT-04 | Com `ACME-170` aberta na worktree externa, rodar `git -C fixtures/workspace/projects/acme_gateway worktree remove --force ../../external/acme-170/acme_gateway` | A visão passa para outra cópia com aviso | parcial |
| 37 | WAT-01 | Salvar um arquivo com rename atômico (vim, VS Code) | Tratado como mudança, não como remoção | sim |

### CLI

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 38 | CLI-05 | `quire --help` e `quire --version` (app aberto e fechado) | Texto no terminal, código 0, nenhuma janela | parcial |
| 39 | CLI-01, CLI-04 | `cd fixtures/workspace/external/acme-170/acme_gateway && quire .` | A janela existente vem para frente; 3 specs destacadas na sidebar; continua 1 janela | sim |
| 40 | CLI-02 | `quire open acme-200` | Seletor com as duas specs (gateway e billing) | sim |
| 41 | CLI-02 | `quire open ACME-142` | Abre a spec direto | sim |
| 42 | CLI-03 | `quire open fixtures/workspace/projects/acme_gateway/.specs/features/acme-142-service-tokens/design.md` | Abre a spec na aba design | sim |

### Plataformas ainda não cobertas (v0.1)

- **WSL:** WSLg (render) e `\\wsl$`/DrvFs (watcher): ver as pendências dos spikes T2 e T3 no `summary.md`.
- **Windows nativo:** saída do CLI no console (P2 da spec) e o instalador `.msi`.

## v0.2

Roteiro manual da v0.2 (`.specs/features/quire-v0-2/spec.md`), com os cenários de perda de dados. **Sempre sobre um workspace gerado** (`scripts/make-fixtures.sh` recria `fixtures/workspace`, que é ignorado pelo git), nunca sobre specs reais. Use o binário de produção (`pnpm --filter desktop tauri build --bundles deb`, depois `target/release/quire`), com `QUIRE_CONFIG="$PWD/fixtures/quire.toml"` e um `QUIRE_INDEX` absoluto descartável. Para os passos do checkbox, ligue "Marcar tarefas" de `acme_gateway` nas Preferências.

Os arquivos de formato ficam em `acme_billing/.specs/features/bill-40-refunds/` (aba "outros"): `formato-crlf-bom.md`, `formato-sem-newline.md`, `formato-misto.md` e, fora do Windows, `formato-link.md` (link para `acme_billing/docs/link-alvo.md`) e `formato-somente-leitura.md`.

**Auto:** "sim" quando um teste automático cobre o passo inteiro (o nome do teste vem entre parênteses), "parcial" quando cobre a lógica mas não a janela.

### Editor e escrita

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 43 | EDT-01, EDT-02 | Abrir `ACME-142`, aba spec, e alternar Ler / Editar / Dividir | Ler por padrão; o editor aparece na primeira vez em até ~0,5 s; Dividir mostra editor e preview lado a lado | parcial (`EditBar.test`) |
| 44 | EDT-07 | Em Editar, digitar `á é ã ç ü` com teclas mortas (ABNT2 e US-intl), colar um parágrafo, Ctrl+Z / Ctrl+Shift+Z, Ctrl+F e substituir | Nada perdido ou duplicado; desfazer volta através de um save | parcial (`codemirror.test`) |
| 45 | EDT-03, EDT-04 | Em Dividir, digitar e parar; rolar o editor até a tabela e o preview até um título | O preview acompanha em < 0,5 s depois da pausa; os dois lados se alinham nos dois sentidos, sem tremer | parcial (`syncScroll.test`) |
| 46 | EDT-05, EDT-06 | Ctrl+S sem alteração; depois alterar e salvar | Sem alteração nada é gravado (o `mtime` não muda); com alteração, o ponto na aba e o "•" no título somem depois de salvar | sim (`store.test`, `write_commands_over_ipc`) |
| 47 | SAV-03 | Em `formato-crlf-bom.md` e `formato-sem-newline.md`, acrescentar uma linha e salvar; rodar `git -C fixtures/workspace/projects/acme_billing diff` | O diff mostra só a linha nova; nada de `^M`, BOM ou "No newline" mudando | sim (`text_formats_survive_a_save_byte_for_byte`) |
| 48 | SAV-03 | Abrir `formato-misto.md` em Editar, alterar e salvar | Aviso "Fins de linha mistos"; o save pede "Normalizar e salvar"; depois, todas as linhas em CRLF | sim (idem) |
| 49 | SAV-05 | Editar `formato-link.md` e salvar (fora do Windows) | `ls -l` mostra que continua link; `docs/link-alvo.md` recebeu o texto | sim (idem) |
| 50 | SAV-04 | Editar `formato-somente-leitura.md` e salvar | Erro "o arquivo é somente leitura" com "Salvar como cópia"; o original fica igual | sim (idem) |
| 51 | EDT-08 | Abrir `gates.jsonl`, `payload.json` e um arquivo > 2 MB | Editar e Dividir desabilitados, com cadeado e o motivo | sim (`EditBar.test`, `write_commands_over_ipc`) |
| 52 | SAV-06 | Com alteração não salva: trocar de aba, de spec, de cópia, abrir a busca, as Preferências, a palette numa spec, `quire open ACME-170` e fechar a janela | Sempre Salvar / Descartar / Cancelar; Cancelar mantém tudo; nada é gravado sem a escolha | parcial (`unsaved.test`) |

### Conflito com o agente (perda de dados)

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 53 | CNF-04 | Sem alteração no editor, `printf '\nDo agente.\n' >> .../acme-142-service-tokens/spec.md` | O editor recarrega sozinho, mantendo o modo; Ctrl+Z desfaz a recarga | parcial (`conflict.test`) |
| 54 | CNF-05 | Com alteração não salva, repetir o `printf` | Aviso fixo "O arquivo mudou no disco"; nada é recarregado nem gravado; a edição continua | parcial (`conflict.test`) |
| 55 | CNF-02, CNF-09 | Salvar nesse estado; "Ver diferenças" | O diálogo de conflito abre; o diff mostra a linha do agente "só no disco" e a sua "só no editor" | parcial (`conflict.test`) |
| 56 | CNF-02 | "Recarregar do disco" / "Sobrescrever" / "Salvar como cópia", um em cada rodada | Recarregar descarta as suas; Sobrescrever grava as suas por cima (só por escolha); a cópia `spec.conflito-AAAAMMDD-HHMMSS.md` aparece em "outros" e o original fica com o texto do agente | parcial (`conflict.test`, `write_commands_over_ipc`) |
| 57 | CNF-03 | Salvar enquanto um laço escreve no arquivo (`while :; do printf x >> spec.md; sleep 0.01; done`) | O save vira conflito; nenhuma escrita do laço some sem "Sobrescrever" | sim (`an_outside_write_between_the_temp_and_the_rename_is_caught`) |
| 58 | CNF-07 | Com alteração não salva, `rm` do arquivo | Aviso "foi apagado no disco"; o buffer continua; "Recriar o arquivo" só por escolha | parcial (`conflict.test`) |
| 59 | CNF-06 | Salvar várias vezes seguidas | Nenhum aviso de conflito, nenhuma recarga, nenhuma reconciliação em laço | sim (`a_save_settles_without_a_reload_cycle`) |
| 60 | SAV-08, RTY-01..04 | Windows: abrir o arquivo em outro programa que trava a exclusão e salvar; repetir alterando o arquivo nesse programa e soltando-o antes de ~1 s | Tenta por ~1 s e mostra "o arquivo está em uso"; o original fica. Alterado e solto durante a espera: o save vira conflito, o texto do outro programa fica no disco e o seu continua no editor; solto sem alteração: grava uma vez, sem conflito | sim (`rty01_…` a `rty04_…` em todos os sistemas; bloqueio nativo em `rty05_a_native_lock_released_during_the_wait` e `a_file_held_without_delete_sharing_is_reported_in_use_after_a_second`, só no CI do Windows) |
| 61 | SAV-01, SAV-10 | Crash: matar o app com `kill -9` durante um save grande (ou rodar `cargo test -p quire-core --test crash`) | O original fica inteiro; se sobrar `.<nome>.quire-…tmp`, a spec mostra o aviso com Remover e o `git status` o mostra como não rastreado | sim (`a_crash_before_the_rename_keeps_the_original`) |
| 62 | SAV-11 | Abrir uma spec em `/mnt/c` (WSL) ou `\\wsl$` (Windows) | Editar e Dividir desabilitados com "escrita desativada neste sistema de arquivos"; checkbox desligado | parcial (`fs_kind`), sem máquina aqui |

**Janela que sobra (RTY-05).** O save confere a impressão digital do disco (tamanho e hash dos bytes) antes do arquivo temporário e de novo imediatamente antes de **cada** tentativa de substituição, inclusive as repetidas enquanto outro programa segura o arquivo (`quire_core::write`). Isso estreita a corrida, mas não a fecha: entre a última conferência que passou e a substituição logo depois (uma leitura do arquivo mais uma chamada de `rename`) outro escritor ainda pode gravar, e essa gravação é substituída. O sistema de arquivos não oferece "substituir só se o conteúdo ainda for X", então o Quire não promete proteção absoluta contra qualquer escritor.

### Várias cópias

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 63 | INS-01, INS-02 | Editar `ACME-170` | A barra diz "Edições vão para feat/acme-170-rate-limit · acme-170/acme_gateway" e avisa que as cópias não são todas iguais | sim (`instances.test`) |
| 64 | INS-03 | Salvar uma mudança em `ACME-142` | Em até 2 s a sidebar e o selo passam a mostrar o badge de versões | sim (`saving_one_identical_copy_makes_the_versions_badge_appear`) |
| 65 | INS-04 | Com alteração não salva em `ACME-170`, `git worktree remove --force` da worktree externa | Nada troca sozinho; aviso com "Salvar como cópia em outra instância"; ao usar, o texto chega à outra cópia e abre o diálogo de conflito | parcial (`instances.test`) |

### Busca, palette, checkbox e idioma

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 66 | SRC-03, SRC-04 | Ctrl+Shift+F, buscar `integracoes token` | Trechos agrupados por spec, termos marcados; ACME-142 aparece uma vez apesar das 3 cópias | sim (`search_groups_by_spec_and_shows_identical_copies_once`) |
| 67 | SRC-05, SRC-07 | Filtrar por projeto, por `tasks.md`, por "só na spec aberta"; buscar `"`, `NEAR(`, `a:b` | Filtros aplicados; nenhuma busca dá erro | sim (`tests/search.rs`) |
| 68 | SRC-06 | Abrir um resultado | A spec abre na cópia do resultado, na aba e na seção, com os termos destacados no texto | parcial (`search.test`) |
| 69 | SRC-02 | Editar um arquivo por fora e buscar a palavra nova | Aparece em ~1 s (reindexa só aquele arquivo) | sim (`changing_one_file_reindexes_only_that_file`) |
| 70 | CMD-01..04 | Ctrl+K dentro do editor; `acm170` + Enter; Esc; `/retry` | Abre com foco no campo; casamento aproximado; setas, Enter e Esc; a busca aparece no mesmo painel, com a branch quando há cópias divergentes | sim (`Palette.test`) |
| 71 | CHK-01..05 | Com "Marcar tarefas" ligado, marcar a T3 de `ACME-170`; depois `git diff` | Só o caractere `[ ]` → `[x]` muda; o progresso da aba, da sidebar e do cabeçalho muda em < 1 s | sim (`checkbox_and_progress_without_the_watcher`, `checkbox.test`) |
| 72 | CHK-03 | Alterar o `tasks.md` por fora e marcar sem recarregar | Aviso "o tasks.md mudou no disco"; nada gravado; aba recarregada | sim (`checkbox.test`) |
| 73 | DEB-10 | `LANG=en_US.UTF-8 target/release/quire`; depois Preferências → Idioma → Português (Brasil) → Salvar | Abre em inglês; troca sem reiniciar; `language = "pt-BR"` no `config.toml` com os comentários | sim (`Preferences.test`, `config`) |
| 74 | DEB-06 | Windows: `quire --help`, `quire --version`, `quire --bogus`, `quire .` num `cmd` e num PowerShell novos | Texto no terminal, códigos 0, 0 e 2; `quire .` abre o app e devolve o terminal | sim, só no CI do Windows |

## v0.3

Roteiro da v0.3 (`.specs/features/quire-v0-3/spec.md`): do critério à evidência e de volta, o lint com um defeito plantado e corrigido no editor, o histórico, a comparação de cópias, o export e a criação de um arquivo ausente. **Sempre sobre um workspace gerado:** `scripts/make-fixtures.sh` recria `fixtures/workspace`, inclusive o repositório `lab/acme_lab` (veja `fixtures/templates/acme_lab/README.md`), que o `fixtures/quire.toml` já inclui. Use o binário de produção:

```bash
scripts/make-fixtures.sh
pnpm --filter desktop tauri build --bundles deb
export QUIRE_CONFIG="$PWD/fixtures/quire.toml" QUIRE_INDEX="$(mktemp -d)/index.sqlite"
target/release/quire
```

`LAB` abaixo é `fixtures/workspace/lab/acme_lab/.specs/features`. **Auto:** como na v0.2; "rodado na T23" quando o passo foi executado com o binário de produção no fim da v0.3, sem olho humano.

### Do critério à evidência

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 76 | REF-04, REF-07 | Abrir `SPEC-10`, aba tasks, e clicar no chip `TOK-01` da T1; depois Alt+← | Abre a aba spec no critério `TOK-01`, com a linha destacada; Alt+← volta à aba tasks na mesma posição; Alt+→ avança de novo | parcial (`references.test`: "TOK-01 in tasks.md opens spec.md…") |
| 77 | REF-06 | No critério `TOK-01`, abrir "Onde TOK-01 é citado" | O painel traz "Da spec à evidência": a T1 com estado e hash, a linha do `validation.md` (PASS, `src/catalog.rs:2`) e o gate do hash; um elo ausente diz o que falta ("Nenhum gate testou os commits destas tarefas.") | parcial (`references.test`: "a criterion's chain…") |
| 78 | REF-09 | Clicar em `src/catalog.rs:2` no `validation.md` | Menu com "Abrir no aplicativo padrão" e "Copiar src/catalog.rs:2"; copiar põe `src/catalog.rs:2` na área de transferência; nada abre sem a escolha | parcial (`references.test`: "a path of code…") |
| 79 | REF-05, REF-11 | Clicar em `AD-001` no `spec.md` da `SPEC-10`; depois "Specs que citam SPEC-10" | "Referenciado em" lista a definição no `STATE.md` e os usos por arquivo (spec → tasks → validation → lessons → outros), com linha e trecho; a busca da spec lista as outras specs que citam a chave | sim (`references_over_ipc_stay_in_their_spec_and_list_citing_specs`) |
| 80 | REF-03 | Abrir `SPEC-12` e "Referenciado em" no `TOK-01` dela | Só os usos da `SPEC-12`: o `TOK-01` da `SPEC-10` não aparece (o ID resolve na própria spec) | sim (idem) |
| 81 | REF-08 | Abrir `SPEC-11`, aba spec, e passar o mouse nas referências das linhas 15 a 18 | Estilo de quebrada; o rótulo diz o motivo (decisão sem definição, linha além do fim, arquivo ou âncora inexistente); o clique não navega | parcial (`references.test`: "a broken reference…") |
| 82 | REF-07 | Com uma alteração não salva em Editar, Alt+← | Salvar / Descartar / Cancelar; Cancelar mantém o texto e a posição | parcial (`references.test`: "going back with unsaved changes…") |

### Lint

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 83 | LNT-04, LNT-02 | Abrir `SPEC-11` e o painel de problemas pelo selo da faixa da spec | 3 erros, 8 avisos e 1 informação, os de `fixtures/templates/acme_lab/expected-lint.json`; o selo da sidebar mostra só erros e avisos; o clique abre o arquivo na linha | sim (`lint_counts_after_the_scan_and_relints_only_the_changed_spec`, `problems.test`) |
| 84 | LNT-05, LNT-01 | Em Editar, apagar a segunda definição duplicada (`spec.md:11`) e salvar | Em até 1 s o `duplicate-id` some do painel e do selo; `git -C fixtures/workspace/lab/acme_lab status` mostra só o `spec.md` alterado | parcial (`problems.test`: "follow lint://changed"; `lint_counts_after_the_scan_and_relints_only_the_changed_spec`) |
| 85 | LNT-06 | Abrir `SPEC-12` (só tem `spec.md`) | Nenhum problema de tarefa nem de evidência | sim (`expected-lint.json`, `clean`) |
| 86 | LNT-07 | `target/release/quire lint fixtures/workspace/lab; echo $?` e o mesmo com `--format json`, `--fail-on warning`, `--bogus` e um caminho inexistente; depois `chmod 000` no `spec.md` da `SPEC-10` e de novo nela | Uma linha `arquivo:linha: severidade regra mensagem` por problema; códigos 1, 1 (JSON válido), 1, 2 e 3; na `SPEC-10` sozinha, 0; com o `spec.md` ilegível, 3 e "cannot read …/spec.md" no stderr, nunca 0; nada escrito (`git status` limpo) | sim (`crates/quire-cli/tests/lint.rs`); rodado na T23 com o binário de release |
| 87 | PKG-01, PKG-02 | Baixar o `quire-cli-<versão>-x86_64-unknown-linux-gnu.tar.gz` da release, conferir o `.sha256`, rodar `./quire lint .specs` e `./quire .` | `sha256sum -c` diz OK; mesma saída e códigos do passo 86; `quire .` diz que o binário só roda `lint`, `status` e `mcp` e sai com 1 | parcial (`tests/standalone.rs`, `scripts/check-cli-libs.sh`); o artefato da release só existe depois da primeira tag |
| 88 | OSS-08 | Abrir a execução do CI de um push | Jobs de Linux e Windows verdes; o passo "quire lint (own specs, informative)" mostra os avisos das `.specs` do Quire sem falhar o job | só no CI, depois do push |
| 88a | CLJ-01 a CLJ-09 | `quire-cli status fixtures/workspace/lab/acme_lab`, o mesmo com `--format json`, com `--spec SPEC-11`, com `--formato` e com um caminho inexistente | Mesmos progresso, próxima tarefa, último gate, problemas e motivos da tela; o que falta aparece como desconhecido; caminhos relativos; códigos 0, 0, 0, 2 e 3; `git status` limpo. Com um link ou junction em `.specs/features` que leva a uma pasta fora do projeto (ESC-03), a pasta aparece em `unread` com o mesmo motivo do `quire lint` e o código é 3 | sim (`crates/quire-cli/tests/state/status.rs`); comparar com a tela é manual |
| 88b | MCP-01 a MCP-06 | Ligar um agente local a `quire-cli mcp <pasta>` (README, "State for scripts and agents"), pedir o estado de uma spec e fechar o agente | O agente vê só `quire_status` e `quire_lint`; o resultado é o do passo 88a; o processo termina com o agente | parcial (`crates/quire-cli/tests/state/mcp.rs`, sessão simulada); o agente real é manual |

### Histórico e comparação

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 89 | HIS-01 | Abrir `SPEC-10` → "Histórico" | Commits que tocaram a pasta, do `HEAD` da cópia, com hash curto, data, autor e assunto; 50 por página | sim (`history_over_ipc_reads_the_lab_and_finds_task_commits`, `history.test`) |
| 90 | HIS-02 | Abrir o `spec.md` num commit antigo | Renderizado como no Ler, sem Editar, com a faixa "commit `<hash>` · `<data>`" e "Voltar à versão atual" | parcial (`history.test`) |
| 91 | HIS-03 | Escolher dois commits; depois um commit e "Comparar com a versão atual" | Diff por linha de cada arquivo da pasta que mudou, do mais antigo para o mais novo | parcial (`history.test`, `a_commit_against_the_disk_is_compared_by_the_app`) |
| 92 | HIS-04 | Clicar no hash da T1 (aba tasks) e no `head` de um gate (aba gates) | Abre o commit: mensagem, data, autor, arquivos alterados e diff da pasta da spec | parcial (`history.test`: "a task hash opens its commit") |
| 93 | HIS-05 | Antes e depois dos passos 89 a 92: `git -C fixtures/workspace/lab/acme_lab status --porcelain; ls -la --time-style=full-iso .git/index` | Nada muda: nem o índice, nem `ORIG_HEAD`, nem refs | sim (`the_panel_reads_history_and_leaves_the_repository_untouched`, `a_hostile_repository_config_runs_nothing`) |
| 93a | HIS-05, USR-09 | `L=fixtures/workspace/lab/acme_lab; git -C $L config uploadpack.allowFilter true; git clone -q --filter=blob:none "file://$PWD/$L" fixtures/workspace/lab/parcial`; "Varrer de novo"; abrir `SPEC-10` na cópia `lab/parcial`, "Histórico" e o commit mais antigo que mudou o `summary.md`; antes e depois: `ls fixtures/workspace/lab/parcial/.git/objects/pack` | A lista e os arquivos do commit aparecem; no lugar do diff, "O conteúdo desta versão não está nesta máquina (clone parcial)…"; nenhum pacote novo em `.git/objects/pack`. Depois de `git show <hash>` no terminal, abrir o commit de novo mostra o diff. Precisa do Git 2.45.1 ou mais novo (ou 2.39.4, 2.40.2, 2.41.1, 2.42.2, 2.43.4, 2.44.1 e as seguintes de cada série); um renome que só o conteúdo ausente confirmaria aparece como removido e adicionado | parcial (`a_partial_clone_is_read_without_downloading`, `history.test`) |
| 93b | HIS-06, USR-09 | O mesmo clone parcial do 93a, com um Git sem o bloqueio (2.43.0, por exemplo) primeiro no `PATH` do app; "Histórico" na cópia `lab/parcial` e depois na `lab/acme_lab`; antes e depois: `ls fixtures/workspace/lab/parcial/.git/objects/pack` | Na parcial: "este clone é parcial… o Quire precisa do git 2.45.1 ou mais novo. Versão encontrada: 2.43.0", nenhum commit listado e nenhum pacote novo; projeto, branch e arquivos continuam normais. Na completa, o histórico abre. Com o Git novo de volta ao `PATH` e o app reaberto, o histórico da parcial abre | parcial (`a_partial_clone_is_refused_with_an_old_git_before_anything_is_read`, `a_complete_clone_is_read_by_any_git`, `history.test`) |
| 94 | HIS-06 | `PATH` sem `git` (`env PATH=/nonexistent target/release/quire`) e "Histórico" | Motivo "o git não está instalado ou não está no PATH"; o resto do app normal | sim (`git` ausente, `outside_a_repository_says_so`) |
| 95 | HIS-07 | Abrir `ACME-170` → seletor de cópias → "Comparar com a aberta" na cópia `feat/acme-170-rate-limit` | Lista de arquivos (iguais, diferentes, só numa) e o diff do `tasks.md` com a T2 marcada; nenhum `git` roda | sim (`copies_compare_through_get_spec_and_read_file`, `compare-view.test`) |

### Export

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 96 | EXP-01, EXP-08 | `ACME-142` → "Exportar" | Só os `.md` como opção (os das abas marcados); `gates.jsonl`, `lessons.jsonl` e `.json` não aparecem | sim (`export.test`) |
| 97 | EXP-02 | Acrescentar `veja ~/notas` ao `spec.md`, salvar e "Exportar HTML" | Antes do diálogo de salvar, a lista do trecho com "pasta pessoal"; Cancelar não grava nada; "Exportar mesmo assim" segue | sim (`export_check_lists_local_paths_and_nothing_else`, `export.test`, `build.test`) |
| 98 | EXP-04 | Salvar o HTML; exportar de novo para o mesmo nome | O diálogo nativo é o do sistema; sobrescrever pede a confirmação dele; nada fica de temporário na pasta | parcial (`an_export_is_created_or_replaced_atomically`); o diálogo nativo exige clique |
| 99 | EXP-01, EXP-03 | Desligar a rede e abrir o HTML no Firefox e no Chromium | Tema claro, diagramas e realce de código; links entre arquivos viram âncoras; nenhuma requisição além do próprio arquivo (aba Rede) | parcial (`build.test`); WebKitGTK conferido na T19 |
| 100 | EXP-05, EXP-06 | "Imprimir ou salvar PDF" → "Imprimir em arquivo" (Linux) ou "Salvar como PDF" (Windows) | PDF A4 com tema claro e fontes embutidas; nenhuma tabela, bloco de código ou diagrama partido quando cabe na página; nenhum título no pé da página; mesmo conteúdo no Windows | parcial (`print.test`); Linux conferido na T20; Windows sem máquina aqui |

### Criar arquivo ausente

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 101 | NEW-01 | Abrir `SPEC-12` | Abas esmaecidas de `design`, `tasks`, `summary` e `validation`; a de `validation` diz "Este arquivo não existe nesta cópia." e oferece "Criar validation.md"; nada é gravado antes do clique | sim (`create.test`) |
| 102 | NEW-02, NEW-04 | "Criar validation.md" | Abre em Editar com `# SPEC-12 — Mesmo ID em outra spec` e as seções do modelo, sem ponto de "não salvo" e sem aviso de conflito; em até 2 s a aba fica normal e o painel de problemas passa a apontar os critérios sem evidência (informação) | sim (`a_missing_primary_file_is_created_from_the_template`, `create.test`) |
| 103 | NEW-02 | Na aba `summary`, rodar `printf '# de fora\n' > $LAB/spec-12-collide/summary.md` e clicar "Criar summary.md" logo depois (se a aba já tiver virado normal, repetir com `design`) | "passou a existir enquanto o Quire criava"; o arquivo fica com `# de fora`, byte a byte | sim (`create.test`, núcleo `template`) |
| 104 | NEW-02, SAV-11 | Abrir uma spec em `/mnt/c` (WSL) ou `\\wsl$` (Windows) com arquivo ausente | "Criar" desligado com "escrita desativada neste sistema de arquivos" | parcial (`create.test`), sem máquina aqui |

### Instalação

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 105 | DEB-12 | Windows: baixar o `.msi` da página de releases e executá-lo | SmartScreen: "O Windows protegeu o computador" com editor desconhecido; "Mais informações" → "Executar assim mesmo" segue para o instalador, como o README descreve | não (exige Windows e um download real) |
| 106 | DEB-13 | Abrir o app com `FONTCONFIG_FILE` apontando para uma configuração sem fontes | Inter e JetBrains Mono nos dois temas e na impressão, sem rede | parcial (`fonts.test`) |

## v0.4

Roteiro da v0.4 (`.specs/features/quire-v0-4/spec.md`): a fila "Precisa de mim" com marcar como visto e pular, o que mudou desde o visto, a faixa de estado, as tasks e o teclado, a busca única, os links para fora da worktree, o retomar, o zoom do app com o painel e a gaveta, e o watcher na abertura. Ficam de fora o lote 4 (T24, T25 e T26), adiado para a v0.5. **Sempre sobre um workspace gerado** e com o binário de produção, sem ganchos de desenvolvimento (a única exceção está marcada no passo 122):

```bash
scripts/make-fixtures.sh
pnpm --filter desktop tauri build --bundles deb   # ou instale o .deb de target/release/bundle/deb/ e rode `quire`
export QUIRE_CONFIG="$PWD/fixtures/quire.toml" QUIRE_INDEX="$(mktemp -d)/index.sqlite"
W="$PWD/fixtures/workspace"
BILL="$W/projects/acme_billing/.specs/features" GW="$W/projects/acme_gateway/.specs/features" LAB="$W/lab/acme_lab/.specs/features"
target/release/quire
```

O estado local (o que você viu, os recentes, o zoom) fica em `user-state/`, ao lado do `QUIRE_INDEX`: um `QUIRE_INDEX` novo começa sem nada visto e sem recentes. Os passos que fecham e reabrem o app usam o mesmo shell, com o mesmo `QUIRE_INDEX`. Os passos que alteram o workspace (`printf`, `chmod`, `mv`, `ln`) são desfeitos no próprio passo ou com um novo `scripts/make-fixtures.sh`. "Orca" é o leitor de tela do GNOME (Super+Alt+S liga e desliga). **Auto:** como na v0.2.

Os três pacotes da mesma candidata (`.deb`, AppImage e MSI, o C6 do nível B do §7.2 das stories) são exercitados pelo autor na T28, que registra versão, sistema, artefato, fixture, cópia e export offline; este roteiro não repete esse passo. O cenário integrado de triagem e a verificação de rede no CI são o nível A, e a semana de uso real do autor é o nível C.

### Precisa de mim e o que mudou

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 107 | QUE-01, TRG-01 | Abrir o app (estado local vazio) | Tela inicial "Precisa de mim", agrupada por projeto e spec: "Gate falhou" em `BILL-31` (fase, linha 3 de `gates.jsonl`), "Concluída sem gate" em `BILL-31` e `ACME-142`, "Erro de estrutura" em `SPEC-11` e "Cópias divergem" em `ACME-170`; cada linha com ícone, motivo, caminho, branch·worktree e há quanto tempo; nenhuma "Mudou desde o visto" (nada foi visto ainda) | sim (`triage_queue_filters_by_intersection_and_resolves_in_the_same_copy`, `queue.test`) |
| 108 | QUE-02, QUE-03, QUE-07 | Na fila: ↓/↑, Home/End; filtrar por projeto `acme_billing` (`/`) e por tipo "Gate falhou"; Enter na linha; Alt+← | Os filtros viram chips com "limpar" e combinam por interseção; Enter abre `BILL-31` no `gates.jsonl`, na linha 3; Alt+← volta à fila com os filtros, o foco e a posição | sim (`queue.test`) |
| 109 | QAC-04 | Limpar os filtros; passar o mouse e focar a linha "Gate falhou" de `BILL-31`; apertar V; o mesmo numa "Concluída sem gate" | O botão "Marcar como visto" fica desabilitado (olho cortado) ao lado do de pular, com o motivo "Sai quando um gate passar." (na "Concluída sem gate": "Sai quando um gate aprovado citar a tarefa."), com a dica do app "Não sai da fila ao ser visto: …"; V avisa "Não dá para marcar como visto: … Sai quando um gate passar." e a linha fica | parcial (`queue-actions.test`, `only_changed_is_cleared_by_seeing`) |
| 110 | CHG-01, SEEN-03 | Abrir `BILL-31` pela barra lateral, na aba spec (o `spec.md` fica visto); Alt+Home; `printf '\nLinha nova do agente.\n' >> $BILL/bill-31-invoice-export/spec.md` | Em ~1 s, linha "Mudou desde o visto" em `BILL-31` (`spec.md`, "alterada há …"), a única da fila que pode ser marcada como vista; marca "alterada" na barra lateral | sim (`the_queue_lists_a_copy_changed_since_seen_until_it_is_seen_again`) |
| 111 | QAC-01, QAC-05 | Focar essa linha pelo teclado e apertar V (com Orca ligado) | A linha sai na hora; aviso "Marcada como vista: … em BILL-31." com "Desfazer"; o foco vai à linha seguinte, visível; o Orca lê o aviso | parcial (`queue-actions.test`, `the_queue_marks_a_changed_row_seen_with_the_seen_undo`) |
| 112 | QAC-01, SEEN-07 | "Desfazer"; depois, com o mouse, o botão do olho da mesma linha (dica "Marcar como visto (V)") e "Desfazer" de novo | "Desfeito: … voltou à fila." e a linha volta; o botão faz o mesmo que o V | parcial (idem) |
| 113 | QAC-02, QAC-03 | Na mesma linha, P; abrir o grupo "Pulados (1)" | Aviso "Pulada: … Volta à fila quando algo mudar nela ou quando o Quire abrir de novo." com "Desfazer"; o foco vai à linha seguinte; o grupo recolhido "Pulados (1)" diz "Fora da fila até algo mudar neles ou até o Quire abrir de novo. Nada disso é salvo." | parcial (`queue-actions.test`) |
| 114 | QAC-03 | No grupo, P na linha pulada; pular de novo pelo botão (dica "Pular por agora (P)") | P ou o botão "Voltar à fila (P)" devolve a linha ("Voltou à fila: …."); o botão de pular faz o mesmo que o P | parcial (idem) |
| 115 | QAC-02 | Com a linha pulada, `printf '\nOutra linha do agente.\n' >> $BILL/bill-31-invoice-export/spec.md` | Em ~1 s a linha volta à fila (algo novo nela) e "Pulados" some | parcial (idem) |
| 116 | QAC-02 | Pular a linha "Gate falhou" de `BILL-31`; fechar e reabrir o app | A linha está de volta na fila e não há "Pulados": pular não é salvo | parcial (idem) |
| 117 | SEEN-01, CHG-02, CHG-03 | Enter na linha "Mudou desde o visto" de `BILL-31` | Abre direto "O que mudou em spec.md", comparando com a versão vista: só as duas linhas dos `printf`, sem commit; "Fechar o que mudou" (✕) volta ao arquivo; de volta à fila (Alt+←), a linha sumiu | sim (`changed.test`, `crates/quire-core/tests/changes.rs`) |
| 118 | SEEN-07 | Em `BILL-31`, menu "Visto" → "Marcar como não visto"; depois "Marcar tudo como visto" (projeto `acme_billing`); "Desfazer" | "N arquivos marcados como não vistos." e depois "N arquivos marcados como vistos." (todas as specs de `acme_billing`, nesta cópia); "Desfazer" diz "Desfeito: as marcas voltaram a ser o que eram." | parcial (`seen.test`) |
| 119 | TRG-03, TRG-08, QAC-04, TSK-06 | `chmod 000 $BILL/bill-31-invoice-export/gates.jsonl`; ver a fila e abrir `BILL-31` (aba tasks e aba `gates.jsonl`); depois `chmod 644` no mesmo arquivo e "Tentar de novo" | Fila: "Gate falhou" e "Concluída sem gate" de `BILL-31` saem e entra "Ilegível" (`gates.jsonl`: "Permission denied (os error 13)"), sem "Marcar como visto" e com "Sai quando o arquivo puder ser lido."; aba tasks: "Gates ilegíveis: Permission denied (os error 13). As tarefas continuam aqui, sem o resultado do gate."; aba `gates.jsonl`: o erro com "Tentar de novo"; com a permissão de volta, tudo volta | parcial (`TasksPanel.test`, `states.test`, `GatesPanel.test`) |
| 119a | TRG-07, QUE-02 | `printf '\nNota local.\n' >> $W/projects/.worktrees/acme-142/acme_gateway/.specs/features/acme-170-rate-limit/tasks.md` (as fixtures dão 3 cópias e só 2 versões de `ACME-170`; isso cria a terceira); depois, Enter na linha "Cópias divergem" de `ACME-170` | Abre o painel "Versões para comparar" sob a linha, com uma caixa por versão (3) e "Comparar as duas" desabilitado; marcar uma terceira desmarca a mais antiga; com duas marcadas, "Comparar as duas" abre a comparação dessas duas versões | sim (`queue.test`: "with three versions or more, two are picked…") |
| 119b | TRG-07, QUE-02 | Com a linha "Cópias divergem" de `ACME-170` na tela, `git -C $W/projects/acme_gateway worktree remove --force $W/external/acme-170/acme_gateway`; antes da fila mudar, marcar duas versões e "Comparar as duas" | Nada abre; aviso "Uma dessas cópias não está mais lá. A fila foi atualizada; nada foi aberto."; o foco fica na fila (na linha ou na mais próxima); recriar o workspace depois | sim (`comparing_two_versions_checks_them_again_first`, `queue.test`) |
| 119c | TRG-07 | Com a linha "Gate falhou" de `BILL-31` na tela, reescrever a linha 3 do `gates.jsonl` como aprovada e apertar Enter nela antes da fila mudar | Nada abre; a fila é atualizada e o foco fica nela | sim (`a_reason_whose_cause_went_away_opens_nothing`, `r4_a_reason_that_stopped_holding_is_gone`) |
| 119d | TRG-07, QUE-02 | `sed -i 's/^- \[ \] T6: /- [ ] T6 (aguardando CI): /' $GW/acme-142-service-tokens/tasks.md`; abrir "Esperando outra coisa (1)"; com a linha da T6 na tela, `sed -i '3a <!-- nota -->' $GW/acme-142-service-tokens/tasks.md` e Enter nela antes da fila mudar; Alt+←; depois `sed -i 's/T6 (aguardando CI)/T6/' $GW/acme-142-service-tokens/tasks.md` e Enter na linha da T6 antes da fila mudar | A primeira abre `ACME-142` no `tasks.md` na linha 25, onde a T6 está agora, e não na 24 que a fila listava; a segunda não abre nada: aviso "Esse motivo não está mais lá. A fila foi atualizada; nada foi aberto.", "Esperando outra coisa" some e o foco fica na fila; recriar o workspace depois | sim (`a_waiting_task_opens_its_line_now_or_nothing`, `r4_a_waiting_task_is_found_again_while_it_waits`, `queue.test`) |

### Faixa de estado, tasks e teclado

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 120 | BAR-01, BAR-05 | Abrir `ACME-142` e clicar em cada item da faixa de estado; abrir o "···" pelo teclado | Progresso, "Próxima T6", "Último gate" com ícone e palavra e a contagem de problemas; cada um leva ao `tasks.md` (na T6), ao gate ou ao painel de problemas; Histórico, Exportar e "Citado por" no "···", operável por setas e Esc | sim (`strip.test`, `crates/quire-core/tests/status.rs`) |
| 121 | BAR-04, GAT-05 | Abrir `SPEC-12` e `ACME-170`; repetir o `chmod 000` do passo 119 e abrir `BILL-31` | "sem tasks" em `SPEC-12`, "nenhum gate registrado" em `ACME-170` e "gates ilegíveis" em `BILL-31`; os outros itens da faixa seguem normais; restaurar com `chmod 644` | sim (`strip.test`) |
| 122 | BAR-04 | **Build de desenvolvimento** (único passo com gancho): `pnpm --filter desktop tauri dev --config '{"build":{"devUrl":"http://localhost:1420/?demo=statuserror"}}'` e abrir qualquer spec | O estado de erro da faixa: "estado indisponível" nas tarefas e no gate, com o motivo na dica, a contagem de problemas ainda visível e a faixa na mesma altura | parcial (`strip.test`); o erro da chamada inteira (índice ocupado) não se reproduz no binário de produção |
| 123 | TSK-04 | `BILL-31` → aba tasks; passar o mouse e focar "Ir para a próxima"; Enter; depois o mesmo em `ACME-142` | Em `BILL-31`, o botão esmaecido continua na ordem do Tab, com a dica do app "Todas as tarefas estão concluídas: não há próxima."; Enter não faz nada; em `ACME-142`, "Ir para a próxima (T6)" seleciona a T6 e rola até ela | parcial (`TasksPanel.test`) |
| 124 | KTS-01, KTS-02 | Preferências → Projetos → ligar "Marcar tarefas" de `acme_gateway` e salvar; `ACME-142` → aba tasks; clicar na T5, ↓ até a T6, Espaço; `git status` da cópia aberta; Espaço de novo; repetir com "Marcar tarefas" desligado | Espaço marca a T6 como o clique (só `[ ]` → `[x]` muda no `tasks.md`) e desmarca de novo; o progresso acompanha; desligado, Espaço não muda o arquivo e a folha avisa | sim (`keyboard.test` das tasks, com hash do arquivo) |
| 125 | KTS-03 | Com Orca: `?` fora de campo de texto; Tab até o fim; Esc; depois Ctrl+K → "Atalhos de teclado" | A folha abre, anunciada pelo título "Atalhos de teclado", com Geral, Zoom, Barra lateral, Precisa de mim (V e P), Tasks (Espaço), Abas da spec, Editor e Paleta; o foco fica preso nela; Esc fecha e devolve o foco onde estava; a paleta abre a mesma folha | parcial (`ShortcutSheet.test`, `catalog.test`) |
| 126 | KTS-04, KBD-04 | Teclado ABNT2 com AltGr de verdade: em Editar no `spec.md` de `ACME-142` e no campo da paleta, digitar AltGr+Q, AltGr+W, AltGr+E, AltGr+[ e AltGr+] | `/`, `?`, `°`, `ª` e `º` entram no texto; nenhum atalho dispara (nem zoom, nem a folha, nem a coluna da direita); o editor desfaz como sempre | parcial (`zoom.test`: "a key typed with AltGr is left to the page"; `layout.test`: Ctrl+Alt+B) |
| 127 | KTS-03 | Com o mouse, passar nas setas de voltar e avançar do topo | Dicas do app "Voltar (Alt+←)" e "Avançar (Alt+→)" | parcial (`catalog.test`) |

### Busca

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 128 | FND-02 | Ctrl+Shift+F na fila e numa spec; depois com uma alteração não salva em Editar | Abre a busca em tela cheia; com alteração não salva, pergunta Salvar / Descartar / Cancelar antes, e Cancelar mantém o editor | sim (`App.regression.test`) |
| 129 | FND-03, FND-02 | Clicar em "Buscar spec ou texto… Ctrl K"; digitar depressa `revogacao`, apagar tudo e digitar `faturas` sem pausa | A lista só mostra o termo atual (trechos de `BILL-31` para `faturas`), sem piscar resultados de `revogacao`; os trechos de conteúdo aparecem a partir da 3ª letra | parcial (`find.test`) |

### Barra lateral com leitor de tela

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 130 | KSB-01, KSB-04 | Com Orca: Tab até a lista da barra lateral; ↑/↓, ←/→, Home/End e Enter | Uma só parada de Tab; o Orca lê cada spec com chave, título e estado e cada projeto como expandido ou recolhido; o item atual é anunciado como atual; Enter abre a spec | parcial (`SidebarKeyboard.test`) |
| 131 | KSB-02 | Com o foco em `SPEC-12`: `mv $LAB/spec-12-collide /tmp/`; depois `mv /tmp/spec-12-collide $LAB/` | Quando a spec some, o foco vai à spec vizinha visível e o Orca a anuncia; nada fica sem foco | parcial (`keyboard.test`: `focusAfterRemoval`) |

### Links para fora da worktree

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 132 | SCU-01 | `BILL-40` → aba "outros" → `notas-externas.md`; passar o mouse em Editar e Dividir | Painel "Link para fora da worktree" com Origem e Destino (`shared/acme_shared/notas-compartilhadas.md`), "Acesso: Fechado" e "Nada deste arquivo foi lido."; Editar e Dividir desabilitados com cadeado e a dica do app com o motivo | parcial (`external.test`) |
| 133 | SCU-05, SCU-03, SCP-02 | Com o link fechado: Ctrl+K e `/fictício fora`; "Exportar" de `BILL-40` com `anexos.md` | Nenhum trecho do destino na busca; a fila não tem linha de arquivo de fora; o export omite as duas imagens de `anexos.md`, com o motivo, e lista o item no aviso: mesma regra no backend e na interface | sim (`external_links_open_only_by_a_choice_for_their_destination`, `build.test`) |
| 134 | SCU-02 | "Abrir para leitura"; ler a barra do editor e a dica de Editar; "Permitir edição"; acrescentar uma linha e salvar; `cat $W/shared/acme_shared/notas-compartilhadas.md` e `ls -l $BILL/bill-40-refunds/notas-externas.md` | Leitura: o texto aparece, "Acesso: Aberto para leitura", e a barra e a dica dizem "a edição deste arquivo fora da worktree ainda não foi permitida" (não "não foi aberto"); edição: Editar libera e o save grava no destino, e o link continua link | sim (`writes_to_a_chosen_destination_need_the_same_destination`, `external.test`) |
| 135 | SCU-02, SCP-04 | Com a edição permitida: `printf '# Outra\n' > $W/shared/acme_shared/outra.md && ln -sfn ../../../../../shared/acme_shared/outra.md $BILL/bill-40-refunds/notas-externas.md` e salvar | "O link passou a apontar para outro arquivo. A escolha que você fez valia para o destino anterior e não vale para este." uma só vez; nada é gravado; a escolha recomeça em "Fechado" | sim (`a_choice_does_not_follow_a_repointed_link`) |
| 136 | SCU-04 | Abrir `link-quebrado.md`; depois `diagrama-externo.png` e "Abrir para leitura" | Link quebrado: "O link aponta para um arquivo que não existe. O Quire não lê, não grava e não cria nada no destino." e `ls $W/shared/acme_shared` sem arquivo novo; na imagem, sem "Permitir edição" e com "Só arquivos Markdown (.md) podem ter a edição permitida." | parcial (`external.test`) |

### Retomar

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 137 | RES-06, RES-01 | Com um `QUIRE_INDEX` novo, abrir o app; depois abrir `BILL-31`, `ACME-142` (aba tasks) e `SPEC-10`; Alt+Home | Primeiro "Ainda não há recentes"; depois "Continuar" com `SPEC-10` e os recentes acima da fila, cada um com cópia, aba e há quanto tempo | sim (`resume.test`, `crates/quire-core/tests/resume.rs`) |
| 138 | RES-02 | Preferências → "Ao abrir" → "Reabrir a última spec"; fechar e reabrir; fechar e rodar `target/release/quire open ACME-170` | Reabre `SPEC-10`; com `quire open`, abre `ACME-170`, que tem prioridade | sim (idem) |
| 139 | RES-04 | Abrir `ACME-170` na cópia `feat/acme-170-rate-limit` (seletor de cópias); fechar; `git -C $W/projects/acme_gateway worktree remove --force $W/external/acme-170/acme_gateway`; reabrir | Nada abre sozinho; o cartão "Continuar" diz "Não está mais disponível" e oferece só as outras cópias de `ACME-170` do mesmo projeto, por escolha | sim (idem); recriar o workspace depois |

### Zoom, painel e gaveta

Janela com 960 px de largura (o mínimo: arrastar a borda até parar) e `ACME-142` aberta. O zoom é o do app (Ctrl+=, Ctrl+-, Ctrl+0), nenhum parâmetro de URL.

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 140 | ZOM-01, ZOM-02, ZOM-05 | Ctrl+= até 200% e mais uma vez; Ctrl+- até 80% e mais uma vez; Ctrl+0 | Passos de 10%; "Zoom N%" fica na barra de status enquanto o zoom não for 100%; nos limites nada muda; Ctrl+0 volta a 100% e o texto some | sim (`zoom.test`) |
| 141 | LAY-02, ZOM-06, BAR-06 | 150% (Ctrl+= cinco vezes, ~640 px CSS); Ctrl+Shift+B; Tab até o último controle do painel; Esc | A coluna da direita abre como painel sobreposto; o fundo escurece e fica inativo; Tab chega ao último controle sem sair do painel; Esc fecha e devolve o foco ao botão, sem dica presa; a trilha mostra o nome da spec (o projeto cede antes); a faixa de estado passa para a 2ª linha ou o "···", sem corte; a busca do topo vira só o ícone | parcial (`layout.test`) |
| 142 | LAY-01, LAY-03, LAY-07 | Ainda a 150%: Ctrl+B, depois o botão da barra lateral no cabeçalho; Esc | A barra lateral abre como gaveta sobre o conteúdo; o botão diz "Ocultar barra lateral" com a gaveta aberta (e "Mostrar" fechada), com `aria-expanded` e a dica com Ctrl+B; o fundo fica inativo; Esc fecha e devolve o foco | parcial (`layout.test`) |
| 143 | LAY-01, ZOM-06 | 130% (Ctrl+0 e Ctrl+= três vezes, ~738 px CSS): repetir os passos 141 e 142 | Painel e gaveta como a 150% | parcial (`layout.test`) |
| 144 | LAY-01 | 120% (800 px CSS, exatamente o limite) | A barra lateral fica encaixada, sem gaveta; a coluna da direita continua como painel | sim (`layout.test`, limite e vizinhos) |
| 145 | ZOM-03, ZOM-04 | Preferências → Zoom, só pelo teclado: Diminuir, Aumentar, Redefinir; deixar em 130%; fechar e reabrir o app | O controle anda com Tab e Enter e mostra o valor; o app reabre a 130%; `"zoom": 130` em `user-state/navigation.json` | sim (`Preferences.test`, `zom_02_…`, `zom_03_…`) |
| 146 | VIS (T29) | 30 s com um mouse de verdade, a 100%: passar sobre o ✕ "Fechar o que mudou" (passo 117), uma aba da spec, um botão de ícone do cabeçalho e uma linha da fila (os ícones de ação); a 150%, abrir o painel pelo botão e apertar Esc | Cada dica é a do app (não a do sistema, nem as duas) e some ao tirar o mouse; depois do Esc o foco volta ao botão sem que a dica reapareça ou fique presa | não (precisa de ponteiro real; a revisão só viu pelo código) |

### Watcher, estado local e rede

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 147 | WAT-03 | Com o mesmo `QUIRE_INDEX`: `target/release/quire open BILL-31`, esperar a varredura terminar, olhar a barra de status e fechar a janela; repetir umas 20 vezes, contando as aberturas com "Watcher desligado" | Zero aberturas com "Watcher desligado": sempre "Watcher ativo" (ou "Watcher ativo, com avisos", com o motivo nos detalhes) | parcial (`store.test`: "keeps the watcher event over an older answer when a scan ends (WAT-03)") |
| 148 | USR-06, USR-04 | Preferências → Estado local; "Esquecer o que vi"; "Esquecer o estado"; desligar "Lembrar o que vi" e abrir um arquivo; `ls -la "$(dirname "$QUIRE_INDEX")/user-state"` | A pasta, os arquivos vistos, o tamanho do texto guardado e os limites; depois de esquecer, nenhuma linha "Mudou desde o visto" e "Ainda não há recentes"; desligado, nada novo é marcado; pasta `drwx------` e arquivos `-rw-------` | parcial (`Preferences.test`, `forget_leaves_an_empty_file`) |
| 149 | USR-09 | Durante o roteiro: `lsof -nP -i -a -c quire; lsof -nP -i -a -c WebKit` (ignore outros apps WebKit abertos) | Nenhuma conexão de rede do Quire | parcial (`scripts/check-no-network.sh` no CI do Linux e `csp.test.ts`; a janela real só aqui) |

## v0.4.2

### Lint durante a edição

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 150 | LED-01, LED-04 | `SPEC-11`, aba spec, Editar; F8 três vezes; Esc; abrir o contador da barra de edição e escolher, só pelo teclado, um item de "Neste arquivo" e um de "Em outros arquivos" | Ícone e sublinhado em 7 linhas; F8 abre a mensagem de cada uma e o leitor de tela a anuncia; contador "3 erros · 8 avisos"; Enter leva o cursor à linha, também no outro arquivo | sim (`lint.test`); o anúncio só com leitor de tela real |
| 151 | LED-02, LED-03, LED-06 | Digitar uma linha no começo, apagar a linha do `AD-099` e olhar o contador e a lista antes de salvar; `git status`; Ctrl+S | Antes de salvar: "· desatualizado", marcas na linha certa, o item do `AD-099` desativado como "linha alterada", `git status` limpo; depois: resultado novo | sim (`lint.test`, `lineMap.test`) |
| 152 | LED-05 | Dividir; "Neste arquivo" sobre a prévia; Enter numa seção; abrir de novo e Esc | A prévia vai à seção e o editor acompanha; Esc devolve o foco ao botão | sim (`lint.test`) |

### Copiar contexto

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 153 | CTX-01, CTX-04 | `ACME-142`, aba tasks, selecionar uma tarefa, "Copiar contexto"; antes de copiar, colar em outro programa; depois "Copiar" e colar | A prévia mostra o texto final e a área de transferência não muda ao abrir; depois de "Copiar" o que se cola é exatamente o texto da prévia; "Cancelar" ou Esc deixam o que havia | sim (`tests/context.rs`, `copy-context.test`) |
| 154 | CTX-02, CTX-03 | Na prévia, ligar e desligar "Incluir caminho absoluto"; olhar a linha "Ocultado:" | Desligada ao abrir; ligada, só o caminho da própria cópia aparece; segredos e caminhos locais reconhecidos vêm ocultos, contados por tipo, sem o valor; um caminho sem aspas leva junto o resto da linha | sim (`ctx_02_absolute_path_only_when_asked_and_only_of_the_copy`, `copy-context.test`) |
| 155 | CTX-05 | Com a prévia aberta, editar o `tasks.md` por fora e salvar | A prévia avisa "Os arquivos mudaram depois desta prévia"; só copia depois de "Atualizar prévia" | sim (`ctx_05_version_follows_the_source`, `copy-context.test`) |
| 156 | CTX-06, CTX-07 | Copiar o contexto de uma tarefa sem `Requirement`; e de uma spec com referência para fora da worktree | A primeira diz que não há critério vinculado; a segunda conta as referências fora da worktree como não lidas, sem ler o arquivo | sim (`ctx_06_task_without_requirement`, `ctx_07_counts_references_out_of_the_worktree`) |
| 157 | CTX-08, CTX-09 | Num webview sem área de transferência (ou com ela recusada), "Copiar" | O texto fica selecionado e focado, com o aviso de como copiar à mão; a nota diz que o histórico da área de transferência não é do Quire | sim (`copy-context.test`) |

### Resumo de requisitos na comparação

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 158 | DIF-01, DIF-02 | `ACME-142`, "Comparar com a aberta" numa cópia com um critério do `spec.md` editado, outro apagado e outro novo | "Requisitos" acima dos arquivos, com "N alterado", "N novo", "N removido" e os ids em cada grupo; só mudar espaços, fim de linha ou a posição de um critério não o torna alterado | sim (`dif_01_dif_02_dif_04_what_counts_as_a_change`, `requirement-summary.test`) |
| 159 | DIF-03 | Pelo teclado, setas/Home/End entre os itens e Enter num deles | Abre o diff de `spec.md` no critério, o foco fica no item e ele é marcado; Tab segue para os arquivos | sim (`requirement-summary.test`) |
| 160 | DIF-04 | Comparar cópias em que só mudou texto fora dos critérios | Nenhum requisito mudou, mas "Há mudanças fora dos requisitos" e "Ver spec.md"; nunca "cópias iguais" | sim (`dif_01_dif_02_dif_04_what_counts_as_a_change`) |
| 161 | DIF-05 | Repetir um id num `spec.md` e comparar | O id aparece em "Não comparados" ("id repetido em" a branch) e não entra nas contagens | sim (`dif_05_a_repeated_id_is_not_compared`, `requirement-summary.test`) |
| 162 | DIF-06, DIF-07 | Comparar com uma cópia sem `spec.md`, e com um `spec.md` que é link para fora da worktree; `git status` e hash da árvore depois | Mensagem com a branch ("Sem spec.md em…", "aponta para fora da worktree e não foi lido"); a lista de arquivos e o diff continuam; nada foi escrito | sim (`dif_06_each_reason_names_its_copy`, `dif_06_a_link_out_of_the_worktree_is_not_followed`, `dif_07_comparing_changes_no_file`) |
