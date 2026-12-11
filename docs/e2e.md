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
| 6 | DUP-02, DUP-03 | Ver `ACME-142` e `ACME-170` na sidebar | ACME-142 sem badge (cópias idênticas); ACME-170 com o badge de 3 versões | sim |
| 7 | DUP-04 | Abrir `ACME-170` | Abre a cópia mais recente (worktree externa, branch `feat/acme-170-rate-limit`) | sim |
| 8 | DUP-05 | Clicar no selo de instância no topo | Popover com branch, tipo, caminho, "modificada há…" e estado (aberta, diverge, idêntica) | sim |
| 9 | DUP-04 | Escolher outra cópia e "Abrir esta"; trocar de spec e voltar | A aba atual se mantém; ao voltar, a cópia escolhida continua | sim |
| 10 | DUP-06 | Ver o topo com uma spec aberta | Branch e worktree da cópia exibida | sim |
| 11 | IDX-01 | Fechar o app, apagar `/tmp/quire-e2e.sqlite*`, abrir de novo | Mesma lista depois da varredura | sim |
| 12 | IDX-02, IDX-03 | Abrir o app de novo sem mudar nada | A lista aparece imediatamente, a partir do cache (medido: 300 specs em ~2 ms) | sim |
| 13 | PST-01 | Abrir Preferências com o `config.toml` sem preset para um projeto | O projeto usa `generic`; o índice registra a sugestão do `exban` | sim |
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
| 87 | PKG-01, PKG-02 | Baixar o `quire-cli-<versão>-x86_64-unknown-linux-gnu.tar.gz` da release, conferir o `.sha256`, rodar `./quire lint .specs` e `./quire .` | `sha256sum -c` diz OK; mesma saída e códigos do passo 86; `quire .` diz que o binário só roda o lint e sai com 1 | parcial (`tests/standalone.rs`, `scripts/check-cli-libs.sh`); o artefato da release só existe depois da primeira tag |
| 88 | OSS-08 | Abrir a execução do CI de um push | Jobs de Linux e Windows verdes; o passo "quire lint (own specs, informative)" mostra os avisos das `.specs` do Quire sem falhar o job | só no CI, depois do push |

### Histórico e comparação

| # | Critério | Ação | Esperado | Auto |
| --- | --- | --- | --- | --- |
| 89 | HIS-01 | Abrir `SPEC-10` → "Histórico" | Commits que tocaram a pasta, do `HEAD` da cópia, com hash curto, data, autor e assunto; 50 por página | sim (`history_over_ipc_reads_the_lab_and_finds_task_commits`, `history.test`) |
| 90 | HIS-02 | Abrir o `spec.md` num commit antigo | Renderizado como no Ler, sem Editar, com a faixa "commit `<hash>` · `<data>`" e "Voltar à versão atual" | parcial (`history.test`) |
| 91 | HIS-03 | Escolher dois commits; depois um commit e "Comparar com a versão atual" | Diff por linha de cada arquivo da pasta que mudou, do mais antigo para o mais novo | parcial (`history.test`, `a_commit_against_the_disk_is_compared_by_the_app`) |
| 92 | HIS-04 | Clicar no hash da T1 (aba tasks) e no `head` de um gate (aba gates) | Abre o commit: mensagem, data, autor, arquivos alterados e diff da pasta da spec | parcial (`history.test`: "a task hash opens its commit") |
| 93 | HIS-05 | Antes e depois dos passos 89 a 92: `git -C fixtures/workspace/lab/acme_lab status --porcelain; ls -la --time-style=full-iso .git/index` | Nada muda: nem o índice, nem `ORIG_HEAD`, nem refs | sim (`the_panel_reads_history_and_leaves_the_repository_untouched`, `a_hostile_repository_config_runs_nothing`) |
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
