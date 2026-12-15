# QUIRE v0.4.2 — Pendências da v0.4

**Idioma:** pt-BR

**Repositório:** `quire`: `crates/quire-core`, `crates/quire-cli`, `crates/quire-win-acl`, `apps/desktop`, `docs/`, `fixtures/`, `scripts/`
**Data:** 2026-12-15
**Status:** spec aprovada em 2026-12-15 (SKI-114); em execução por lotes
**Complexidade:** Large. Verificação: `full`
**Design:** `design.md` · **Tarefas:** `tasks.md` · **Resumo:** `summary.md`

**Em uma frase:** a v0.4.2 fecha as 12 pendências da v0.4 em 5 lotes, sem rede e sem IA, antes da v0.5.

**Como ler**
- Requisito **sem marca** vem de fonte: stories v2 da v0.4 ou a issue.
- **[P]** é proposta da spec, aceita na aprovação, sem fonte anterior.
- **[H]** é hipótese não testada.
- Os requisitos de segurança (seção 9) somam-se aos critérios de cada item e vencem em caso de conflito.

## 1. Escopo

| Issue | Item | Story | IDs |
| --- | --- | --- | --- |
| SKI-51 | Listagens e temporários dentro do escopo | auditoria | ESC |
| SKI-49 | Explicar erros e arquivos especiais | testes da v0.4 | MSG |
| SKI-54 | Qual cópia abre com conteúdo igual | DUP-04 | DEF |
| SKI-53 | Defeitos pequenos | revisões da v0.4 | AJU |
| SKI-46 | Criação atômica | C5 | ATM |
| SKI-50 | Estado local no Windows corporativo | auditoria | WIN |
| SKI-47 | Layout a 960 px e com zoom | revisões da v0.4 | LZO |
| SKI-48 | Ajustes na fila | revisões da v0.4 | FIL |
| SKI-45 | Lint enquanto edito | B5 | LED |
| SKI-44 | Copiar contexto | A5 | CTX |
| SKI-55 | Resumo de diferenças por requisito | A6 | DIF |
| SKI-56 | CLI com JSON e MCP, somente leitura | P6 | CLJ, MCP |

**Fora:** IA e rede (v0.5); comparar com arquivos sem commit (SKI-40); teste em Windows real (SKI-52, publica com a nota "Windows testado só no CI").

**Regras que valem para todo item** (herdadas da v0.4)
- Sem rede. Git só leitura. `quire-core` sem Tauri. `unsafe` só em `quire-win-acl`.
- Nada escreve em pasta de spec além das gravações explícitas que já existem.
- Fixtures sintéticas em código, teste, evidência e commit.
- Toda tela nova ou mudada cumpre a Definition of Done de UX (UX-01 a UX-13) e textos em PT e EN.
- README, CHANGELOG e `docs/` atualizados quando o comportamento muda.

## 2. Lotes, ordem e dependências

```mermaid
flowchart LR
  V041["v0.4.1"] --> L1
  L1["Lote 1: SKI-51, 49, 54, 53"] --> L2["Lote 2: SKI-46, 50"]
  L2 --> L3["Lote 3: SKI-47, 48, 45"]
  L3 --> L4["Lote 4: SKI-44, 55"]
  L4 --> L5["Lote 5: SKI-56"]
  L5 --> F["Fechamento: auditoria, revisão, teste, CI"]
  F --> OK["Sinal final: merge, tag, release"]
```

| Lote | Ordem | Depende de | Iris (telas) | Cipher (segurança) |
| --- | --- | --- | --- | --- |
| **1** | 51 → 49 → 54 → 53 | base da v0.4.1 | Revisa depois: 49 e 53. Não bloqueia o começo | Audita 51 |
| **2** | 46 → 50 | lote 1 | Só a mensagem de recusa | Desenha a máscara da 50 **antes**; audita 46 e 50 |
| **3** | 47 → 48 → 45 | 45 usa as mensagens da 49 | Desenha as marcas da 45 **antes**; revisa 47 e 48 | Não precisa |
| **4** | 44 → 55 | 51 (escopo); 47 (layout) | Desenha a prévia e o resumo **antes** | Revisa 44 (conteúdo que vai para a área de transferência) |
| **5** | CLI → MCP | 51, 54, 49 | Não precisa | Revisa o desenho **antes** e audita depois |

- **Por que a 51 primeiro:** é a barreira que o contexto copiado, o resumo e a CLI reusam.
- **Por que a 56 por último:** o JSON expõe a cópia padrão (54), os estados de arquivo (49) e o escopo (51). Fazer antes seria congelar o que ainda vai mudar.
- A Iris pode desenhar os lotes 3 e 4 enquanto o 1 e o 2 são implementados.
- **[H] Para correr:** o lote 2 (Rust) e o lote 3 (telas) podem andar em paralelo, porque não devem tocar os mesmos arquivos. A publicação segue v0.4.1, v0.4.2, v0.5.0.

## 3. Lote 1

### SKI-51: listagens e temporários dentro do escopo
- **ESC-01:** QUANDO a pasta `.specs`, `features` ou a pasta de uma spec resolve para fora da worktree ENTÃO a varredura (`scan::list`), o lint e o watcher DEVEM recusar a pasta antes de listar.
- **ESC-02:** QUANDO o app vai listar ou remover temporários ENTÃO DEVE revalidar o escopo da pasta antes de agir; se recusada, nada é listado nem removido.
- **ESC-03 [P]:** QUANDO uma pasta é recusada ENTÃO o sistema DEVE mostrar o motivo (nunca omitir em silêncio) sem listar nomes de dentro do destino externo.
- **ESC-04:** QUANDO o link aponta para dentro da worktree ENTÃO o sistema DEVE funcionar como hoje (C4a).
- **ESC-05 [P]:** o design DEVE listar todas as enumerações de diretório do código e dizer qual passa pela verificação de escopo.

**Verificar:** testes com link simbólico (Linux) e junção (CI Windows), um por caminho (varredura, lint, watcher, temporários); um teste troca a pasta por um link entre a listagem e a ação; nenhum nome do destino externo aparece na saída. Continua existindo uma janela mínima entre checar e agir: documentar, sem prometer proteção absoluta [P].

### SKI-49: explicar erros e arquivos especiais
- **MSG-01:** QUANDO a configuração é inválida ENTÃO o app DEVE mostrar, no lugar do estado vazio, a causa, o arquivo e a linha. **[P]** Sem linha disponível, mostra causa e arquivo; o botão "Tentar de novo" relê o arquivo. O app continua sem gravar por cima da config que não leu.
- **MSG-02:** QUANDO o `QUIRE_INDEX` é recusado ENTÃO o app DEVE explicar numa janela, no idioma do app.
- **MSG-03:** QUANDO o lint aponta um problema ENTÃO DEVE explicar o motivo em linguagem comum, sem códigos como `outside_repo`; para um link que existe, diz por que ele não vale. **[P]** O campo `code` continua no `--format json`, porque scripts dependem dele.
- **MSG-04:** QUANDO há um pipe no lugar de um arquivo da spec ENTÃO a spec, a fila e o lint DEVEM dizer "arquivo especial, não lido"; uma pasta cujo `spec.md` é pipe continua aparecendo e nada trava.

**Verificar:** testes de config inválida (TOML quebrado, preset em ciclo, valor inválido); teste da mensagem de `QUIRE_INDEX` relativo e dentro de `.specs`; teste que procura códigos internos nas mensagens dos dois idiomas; fixture com FIFO no Linux. **Windows:** não há FIFO no sistema de arquivos; MSG-04 não é testado lá.

### SKI-54: cópia principal quando o conteúdo é igual
Seja **V** a cópia que o DUP-04 escolheria hoje (modificada mais recentemente, desempate por caminho). **Cópia principal** é o checkout que não é worktree ligado.

- **DEF-01:** QUANDO a cópia principal tem o mesmo conteúdo que V ENTÃO o sistema DEVE abrir a principal, mesmo que V seja mais nova.
- **DEF-02:** QUANDO o conteúdo da principal difere de V ENTÃO DEVE abrir V, como hoje.
- **DEF-03 [P]:** QUANDO não há cópia principal (só worktrees, repositório bare) ENTÃO vale o DUP-04. Com dois clones principais iguais, vale a mais recente entre eles.
- **DEF-04 [P]:** a mesma regra DEVE valer na sidebar, na paleta, no `quire open`, nos links de referência cruzada e no JSON da CLI.

Trocar de cópia à mão continua valendo até o fim da sessão. Um motivo da fila e o "Continuar" seguem abrindo a cópia deles.

**Atenção:** a escolha está em `model::default_index` e há uma segunda ordenação por data em `reference_index.rs` (busca de spec por chave).

**Verificar:** teste de unidade (worktree mais novo com mesmo conteúdo abre a principal; conteúdo diferente abre o mais novo; sem principal); fixture com `git worktree add` real, no Linux e no Windows (CI).

### SKI-53: defeitos pequenos
- **AJU-01:** QUANDO o documento vira PDF ENTÃO uma linha de tabela NÃO DEVE ser cortada entre páginas. **[P]** Exceção: linha maior que uma página.
- **AJU-02:** QUANDO salto por uma referência ENTÃO o índice DEVE destacar a seção de destino.
- **AJU-03:** a tela de erro de aba DEVE seguir o visual do app (tokens, tipografia e botão padrão).
- **AJU-04:** as setas de Alt+← e Alt+→ nas dicas e na folha de atalhos DEVEM usar a fonte do app e ficar separadas do "+".
- **AJU-05:** QUANDO busco na paleta ENTÃO um resultado que contém o termo em sequência DEVE vir antes de um que só casa letras soltas no início de palavras.
- **AJU-06:** o caso "Alterações não salvas" que não some após Ctrl+Z DEVE ser reproduzido e corrigido, ou descartado com registro. **[P]** Testar: editar e desfazer; salvar, editar e desfazer; o mesmo com arquivo CRLF. Se o texto difere do salvo (editar, salvar, desfazer), o aviso é correto e fica.
- **AJU-07 [P]:** QUANDO confirmo "Permitir edição" num link externo ENTÃO o foco DEVE ir para o editor, na posição em que estava, e o leitor de tela DEVE anunciar que a edição foi permitida. "Fechar acesso" continua alcançável por teclado. É o comportamento atual; quem clicou quer editar e nada grava sem salvar.

**Verificar:** vitest para AJU-02, 05, 06 e 07; teste do CSS de impressão e um PDF manual com tabela longa sintética (AJU-01); capturas para AJU-03 e 04. **Windows:** PDF, fonte e visual não são vistos lá.

## 4. Lote 2

### SKI-46: criação atômica (ATM, story C5)
- **ATM-01:** QUANDO o sistema cria um arquivo por criação exclusiva (template, cópia de conflito ou recriação após remoção) ENTÃO DEVE usar o mesmo caminho de código, com teste cobrindo os três casos.
- **ATM-02:** QUANDO hard link não está disponível ENTÃO DEVE publicar o arquivo inteiro e de forma exclusiva, ou informar o erro antes de criar o destino.
- **ATM-03:** QUANDO um segundo autor cria o arquivo primeiro ENTÃO DEVE conservar exatamente os bytes dele; um leitor só vê ausência ou conteúdo inteiro.
- **ATM-04:** QUANDO a criação é interrompida ENTÃO o destino DEVE ficar ausente ou inteiro; o teste interrompe um processo filho em pasta descartável (como o `crash.rs`).

**Lacuna atual:** sem hard link, `write.rs` (`create_new_name`) cria o destino e escreve nele direto. Um leitor, ou uma queda, pode ver o arquivo pela metade.
**[H] Risco:** só recusar (segunda opção do ATM-02) impediria criar arquivos em sistemas sem hard link, como montagens 9p do WSL. **[P]** Tentar antes uma renomeação que não substitui; recusar só se ela também não existir. O mecanismo é escolhido no design, respeitando a regra de `unsafe`.

**Verificar:** testes com o sistema de arquivos falso (hard link negado, falha no meio, segundo autor); teste de interrupção no Linux e no Windows (CI). Montagem 9p real não é testada no CI.

### SKI-50: estado local no Windows corporativo
- **WIN-01:** QUANDO o app avalia a pasta de estado ENTÃO DEVE usar a permissão efetiva, com permitir e negar juntos.
- **WIN-02:** DEVE verificar todos os antepassados da pasta de estado, com `FILE_WRITE_ATTRIBUTES` na máscara.
- **WIN-03:** a migração de um `seen.sqlite` antigo em WAL DEVE ter teste no Windows.
- **WIN-04:** o CI do Windows DEVE cobrir o que dá para simular; as notas da versão DEVEM dizer que OneDrive, perfil gerenciado e segunda conta real não foram testados.
- **WIN-05 [P]:** entrada que não dá para avaliar, ou lista ilegível, recusa a pasta (falha fechada) e explica; o app segue funcionando sem lembrar o estado.

**[H] Cuidado:** a raiz do disco costuma deixar usuários comuns criarem pastas. Se a máscara dos antepassados tratar "criar" como perigo, o app pode recusar todo perfil. A máscara dos antepassados deve mirar quem consegue apagar, renomear ou trocar permissões no caminho. O Cipher define antes do código.

**Verificar:** regras puras do `policy` testadas em qualquer sistema (permitir, negar, herança, antepassados); CI Windows com permissões reais em pasta temporária. **Não testável:** OneDrive, perfil gerenciado, segunda conta real.

## 5. Lote 3

### SKI-47: layout a 960 px e com zoom
- **LZO-01:** QUANDO a janela tem 960 px a 150% ENTÃO os ícones da direita do cabeçalho DEVEM aparecer inteiros; a trilha cede espaço primeiro.
- **LZO-02:** QUANDO, a 960 px, peço os avisos ("N avisos" ou Ctrl+Shift+B) ENTÃO DEVE abrir a coluna ou a gaveta. **[P]** Esc fecha e devolve o foco.
- **LZO-03:** numa coluna de 320 px, cada aviso do config DEVE ocupar menos linhas que hoje. **[P]** Escopo e chave numa linha própria; mensagem em até 2 linhas, texto completo acessível.
- **LZO-04:** a 960 px o painel DEVE mostrar um só botão de fechar.
- **LZO-05:** "Comparar as duas" NÃO DEVE ficar colado à barra de status. **[P]** Pelo menos 8 px de respiro com a lista rolada até o fim, em 960×600.
- **LZO-06:** QUANDO o zoom é diferente de 100% ENTÃO a barra de status DEVE mostrar "Zoom N%"; a 100% não mostra. Atualiza a ZOM-05.
- **LZO-07 (achado na conferência da v0.4.1):** QUANDO o topo mostra projeto e branch, inclusive na comparação de cópias a 1280 px, ENTÃO o nome da branch DEVE encolher antes do nome do projeto, que continua legível. O nome completo dos dois aparece na dica.

**Verificar:** matriz UX-12 com capturas na janela real; vitest para LZO-02, 04 e 06. **Windows:** visual não é visto lá.

### SKI-48: ajustes na fila
- **FIL-01:** cada linha que abre algo DEVE indicar isso com uma seta.
- **FIL-02:** o botão desabilitado DEVE ter contraste de pelo menos 3:1, nos dois temas.
- **FIL-03:** o cabeçalho e a fila DEVEM usar a mesma contagem e as mesmas palavras para versões e cópias.
- **FIL-04 [P]:** a faixa "Nenhuma spec encontrada para …" DEVE sumir no primeiro destes eventos: fechar a faixa, navegar, a fila mudar ou chegar um novo pedido de abrir. Sem sumir por tempo. A issue pede uma regra testada; esta é a regra proposta.

**Verificar:** um teste por evento da FIL-04; teste de contraste dos tokens; teste da contagem com 2 versões em 3 cópias.

### SKI-45: lint visível enquanto edito (LED, story B5)
- **LED-01:** QUANDO um arquivo tem problemas ENTÃO o editor DEVE mostrar marca na calha e sublinhado, com mensagem ao passar o mouse e por teclado; ícone e palavra, não só cor.
- **LED-02:** QUANDO há salvamento ou recarga externa ENTÃO a lista DEVE ser atualizada; NÃO recalcula a cada tecla.
- **LED-03:** cada diagnóstico DEVE ficar vinculado à cópia, ao arquivo e à versão analisada. Enquanto divergirem do buffer, DEVE aparecer "resultado desatualizado (antes da última gravação)" as marcas acompanham o texto editado e o salto continua valendo no arquivo aberto; se a linha marcada foi apagada, o item fica desabilitado com "linha alterada". Após conflito, a resposta antiga é ignorada.
- **LED-04:** a barra de edição DEVE mostrar um contador clicável com lista rápida (`arquivo:linha`) que salta para a linha, quando válido.
- **LED-05:** no modo Dividir, o índice DEVE continuar disponível na prévia.
- **LED-06:** DEVE haver estados de carregando e de erro do lint; editar e executar o lint NÃO grava nem transmite o buffer.

**Fora [P]:** correção automática, lint do texto não salvo, painel de problemas novo.

**Verificar:** vitest para os 6 (inclusive resposta atrasada e conflito); hash da árvore antes e depois (LED-06); captura da calha nos dois temas e roteiro de teclado.

## 6. Lote 4

### SKI-44: copiar contexto (CTX, story A5)
- **CTX-01:** QUANDO aciono "Copiar contexto" ENTÃO o sistema DEVE abrir uma prévia com o texto simples final: chave e título da spec, tarefa (id, título, "Pronto quando", "Depende de"), critérios com id, referências resolvidas, repositório, branch·worktree e `arquivo:linha`. Abrir a prévia não toca a área de transferência.
- **CTX-02:** os caminhos DEVEM ser relativos à cópia por padrão; "incluir caminho absoluto" começa desligada em cada prévia.
- **CTX-03:** o texto final, inclusive campos livres, DEVE ser inspecionado, **ocultando** na prévia os segredos e os caminhos locais reconhecidos e avisando quantos de cada tipo, sem mostrar o valor. A exceção é o caminho da própria cópia, quando a pessoa liga "incluir caminho absoluto".
- **CTX-04:** QUANDO clico em "Copiar" ENTÃO DEVE escrever exatamente o texto exibido; "Cancelar" preserva o conteúdo anterior da área de transferência.
- **CTX-05:** QUANDO a origem muda com a prévia aberta ENTÃO a prévia DEVE ficar marcada como desatualizada ou pedir atualização e nova revisão antes de copiar.
- **CTX-06:** QUANDO a tarefa não tem `Requirement` ENTÃO a prévia DEVE dizer "sem critério vinculado".
- **CTX-07:** conteúdo externo à worktree NÃO DEVE ser lido para montar o contexto.
- **CTX-08:** QUANDO a área de transferência está indisponível ou recusada ENTÃO a prévia DEVE permanecer com o texto selecionável e dizer como copiar à mão; testes com área de transferência simulada nos dois sistemas.
- **CTX-09:** a prévia DEVE dizer que o app não controla o histórico da área de transferência nem o acesso de outros programas a ela; nada é executado nem enviado.

**[P] Duas entradas, tarefa e spec.** Os critérios da story só detalham a tarefa; a issue fala em "contexto da spec".
- Entrada: botão na tarefa e no cabeçalho da spec.
- Spec: chave e título, status, progresso, próxima tarefa, ids de requisito, repositório, branch·worktree e caminho da pasta. CTX-02 a 05 e 07 a 09 valem igual.
- Referência que não resolve aparece como "não encontrada".
- **Fora:** botão por critério (o id do critério já vai no contexto da tarefa), ação na paleta, modelos de texto editáveis.

**Verificar:** testes do texto gerado (Rust) para os dois tipos; vitest para prévia, cancelar, desatualizado e falha da área de transferência; uma colagem manual no Linux (Wayland). **Windows:** área de transferência real não é testada.

### SKI-55: resumo de diferenças por requisito (DIF, story A6)
A fonte é uma linha: "resumo de diferenças por requisito/tarefa/gate no comparar cópias". A issue fala em requisito por requisito. **Todos os critérios abaixo são [P].**

**Escopo:** só requisitos do `spec.md`, entre duas cópias, na tela de comparar. Tarefas e gates ficam fora: a tela já mostra o diff por linhas e a fila já mostra o último gate.

- **DIF-01:** QUANDO comparo duas cópias ENTÃO o sistema DEVE listar os ids de requisito **novos**, **removidos** e **alterados**, com contagem e o nome das duas branches. Com três ou mais cópias, vale o par escolhido em "Escolher cópias".
- **DIF-02:** "alterado" DEVE significar texto do critério diferente depois de ignorar fim de linha e espaços repetidos. Mudar só de posição não conta. Id renumerado aparece como removido e novo, sem adivinhar.
- **DIF-03:** QUANDO aciono um item ENTÃO DEVE abrir o diff por linhas naquele ponto; o resumo funciona por teclado.
- **DIF-04:** QUANDO há mudança no `spec.md` fora dos critérios ENTÃO DEVE dizer "há mudanças fora dos requisitos". Resumo vazio nunca significa "cópias iguais".
- **DIF-05:** QUANDO um id se repete numa cópia ENTÃO DEVE mostrar "id repetido" e não comparar aquele id.
- **DIF-06:** QUANDO falta `spec.md`, não há ids, o arquivo é ilegível ou é link externo ENTÃO DEVE dizer o motivo; o diff por linhas segue onde for possível.
- **DIF-07:** o resumo NÃO DEVE escrever nada nem usar rede.

**Verificar:** testes de tabela no núcleo (cada caso de DIF-02 e DIF-05/06, com CRLF); vitest da tela; hash da árvore antes e depois.

## 7. Lote 5

### SKI-56: CLI com JSON e servidor MCP, somente leitura
MCP é o protocolo que deixa um agente de IA consultar uma ferramenta local. Aqui ele roda por entrada e saída do próprio processo (`stdio`), sem porta e sem rede. **Todos os critérios abaixo são [P]**; a fonte dá só o objetivo, "somente leitura, só nos caminhos configurados".

**Menor escopo útil:** um comando novo (`quire status`), o `quire lint --format json` que já existe, e duas ferramentas MCP que devolvem o mesmo JSON. Nada de review: a proposta de evolução (seção 6.1) pede para não ampliar a CLI antes de os contratos de review estabilizarem. Por isso o formato sai marcado como **experimental**.

**CLI**
- **CLJ-01:** `quire status [caminhos…] --format json|text` DEVE usar os mesmos caminhos e opções de config e preset do `quire lint`.
- **CLJ-02:** o JSON DEVE trazer `schema` (versão do formato) e, por spec: chave, pasta, título, projeto e cópias (branch, tipo, se é a padrão, status do cabeçalho, progresso, próxima tarefa, último gate, contagem do lint, motivos da fila e o que ficou desconhecido), além dos arquivos não lidos e o motivo.
- **CLJ-03:** `--spec <chave ou pasta>` DEVE acrescentar tarefas (id, título, feita, fase, categoria da nota, requisitos) e requisitos (id, `arquivo:linha`). Não devolve o texto dos documentos.
- **CLJ-04:** os valores DEVEM vir das mesmas regras do núcleo usadas pelo app. Sem o sinal "mudou desde que vi": a CLI não lê nem grava o estado pessoal nem o índice do app.
- **CLJ-05:** o desconhecido DEVE sair como desconhecido, nunca como aprovado ou "sem bloqueio".
- **CLJ-06:** link para fora da worktree NÃO DEVE ser lido; entra na lista de não lidos.
- **CLJ-07:** caminhos DEVEM ser relativos à raiz informada.
- **CLJ-08:** saída 0 quando leu, 2 para erro de uso, 3 quando não consegue ler o caminho ou a config. Só o resultado vai para a saída padrão.
- **CLJ-09:** DEVE funcionar no `quire-cli` avulso, sem WebKit nem GTK.

**MCP**
- **MCP-01:** `quire mcp <caminhos…>` DEVE atender só por `stdio`, sem abrir porta. Exige ao menos um caminho.
- **MCP-02:** DEVE expor só `quire_status` (com spec opcional) e `quire_lint`, marcadas como somente leitura, com o mesmo JSON da CLI.
- **MCP-03:** as raízes são fixadas na partida. As ferramentas NÃO DEVEM aceitar caminhos; a spec é escolhida por chave ou pasta. Chave ambígua devolve as opções, sem escolher.
- **MCP-04:** cada chamada DEVE ler o disco de novo.
- **MCP-05:** entrada inválida vira erro da ferramenta, sem derrubar o servidor; ele encerra quando a entrada fecha.
- **MCP-06:** nada de escrita, busca, diff, recursos, prompts ou transporte HTTP nesta versão.

**Aviso no README:** o Quire não usa rede, mas o agente conectado pode mandar o que recebeu para o provedor dele. Ligar o servidor é escolha de quem configura o agente.

**Nota técnica:** o SDK oficial em Rust (`rmcp`, recursos `server` e `transport-io`) é candidato e traz um runtime assíncrono (tokio). Conferir licença, tamanho e o `check-cli-libs.sh`.

**Verificar:** testes de contrato do JSON com fixtures; comparação CLI × MCP; hash da árvore antes e depois; `check-no-network.sh` passa a rodar `status` e uma sessão MCP; `check-cli-libs.sh` no binário; sessão MCP simulada no CI Linux e Windows; uma conexão manual com um agente real no Linux, só com fixtures.

## 8. Fechamento

- [ ] CI verde no Linux e no Windows, incluindo rede zero, `unsafe` e bibliotecas da CLI.
- [ ] Cada ID tem teste ou evidência apontada na `tasks.md` (UX-13).
- [ ] Cipher auditou 51, 46, 50, 44 e 56; Iris revisou as telas.
- [ ] Teste de usuário com fixtures no Linux.
- [ ] Notas da versão: "Windows testado só no CI" e os limites da WIN-04.
- [ ] Iris checou o app empacotado.
- [ ] Sinal final para merge, tag e release.

**O que ninguém testa sem um Windows:** visual e fontes (WebView2), PDF, área de transferência real, OneDrive, perfil gerenciado, segunda conta. O CI cobre compilação, testes, junções, permissões simuladas e a sessão MCP.

## 9. Requisitos de segurança

Resumo da revisão de segurança de 2026-12-15. Cada um tem resultado observável e só usa dados sintéticos.

| ID | Vale para | Requisito |
| --- | --- | --- |
| SEG-01 | SKI-51 | A pasta é aberta e validada, e a listagem sai dessa abertura. Conferir pelo nome e reabrir pelo caminho não basta. Pasta externa, ilegível ou substituída devolve recusa com motivo e caminho relativo; nada do destino entra na saída nem no índice |
| SEG-02 | SKI-51 | Remover um temporário revalida no clique a identidade da pasta e do item, o tipo regular e o nome no formato do Quire. Identidade que a plataforma não garante é recusa |
| SEG-03 | SKI-50 | O acesso efetivo de contas comuns é avaliado na rota inteira, por identidade. Criar uma pasta irmã não é motivo de recusa; controlar, apagar ou redirecionar um elo é. O que não dá para decidir é recusa sem gravação, com aviso e app utilizável |
| SEG-04 | SKI-50 | Banco, auxiliares e temporários nascem protegidos. A migração de um banco antigo em WAL recupera as transações confirmadas, pode ser retomada e, numa rota recusada, deixa os arquivos antigos intactos |
| SEG-05 | SKI-44 | O texto final esconde segredos reconhecidos e caminhos absolutos vindos da origem, em todos os campos, e diz quantos itens saíram sem revelar valores. O caminho absoluto opcional afeta só o caminho da cópia escolhida |
| SEG-06 | SKI-44 | A prévia avisa que outros programas e o histórico do sistema podem ler o que for copiado, e que o filtro não reconhece todo dado confidencial |
| SEG-07 | SKI-56 | Só `stdio`, só leitura, só as duas consultas, raízes fixas na partida. O processo e os filhos não abrem rede, verificado no binário empacotado |
| SEG-08 | SKI-56 | Texto de spec é dado sem autoridade: nomes, descrições e esquemas das ferramentas são estáticos; títulos e notas ficam em campos de dados, com tamanho limitado e sem caracteres de controle |
| SEG-09 | SKI-56 | Caminho absoluto, remoto, credencial e perfil de usuário ficam fora dos resultados e dos erros |

## 10. Fontes

- Stories v2 da v0.4 (A5, A6, B5, C5 e regras R1 a R4), `spec.md` e `tasks.md` da v0.4, issues SKI-44 a 56 e 114, decisões do autor de 2026-12-15.
- Os defeitos e limites que originaram os itens estão em "Para a v0.5", no `tasks.md` da v0.4.
