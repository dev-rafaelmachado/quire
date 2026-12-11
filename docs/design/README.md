# Design

Direção visual: **neutro moderno, escuro primeiro**, layout de **três colunas**. Fontes: Inter (UI) e JetBrains Mono (código, IDs, hashes).

## Referência

Os wireframes são HTML estático (nomes sintéticos), abertos direto no navegador. Adicione `?light` na URL para ver o tema claro.

| Tela | Arquivo | O que mostra |
| --- | --- | --- |
| Leitura de uma spec | `wireframes/1-leitura.html` | Projetos e specs, abas dos arquivos, conteúdo, outline, hover de rastreabilidade de ID, `arquivo:linha` clicável |
| Tasks por fase | `wireframes/2-tasks.html` | Fases colapsáveis, diagrama de dependência em chips, detalhe da task, checkbox somente leitura |
| Gates e lessons | `wireframes/3-gates.html` | Tabela de gates com filtros, linha de falha expandida, lessons no painel lateral |
| Instâncias e diff | `wireframes/4-instancias.html` | Badge "N versões", popover de instâncias, diff lado a lado |

## Estrutura da janela

- **Barra superior (48 px):** logo, breadcrumb projeto / spec, busca (Ctrl K), badge da instância, preferências.
- **Coluna esquerda (272 px):** projetos (git) com specs, filtro, status e progresso, rodapé com o scan.
- **Centro:** abas dos arquivos que existem na spec (com contagens), faixa de metadados e ações, conteúdo.
- **Coluna direita (248–320 px, contextual):** outline na leitura, detalhe da task em tasks, lessons em gates, arquivos alterados no diff.
- **Barra de status (28 px):** watcher, contagem de specs, estado do índice.

## Tokens

`tokens.css` define as variáveis do tema escuro (`.qd`) e do claro (`.ql`) com os mesmos nomes. Mapeie para o Tailwind (`theme.extend.colors`) apontando para `var(--...)`, de modo que trocar o tema é só trocar a classe na raiz.

## Princípios

- **Cor com significado, nunca só cor:** estados usam ícone e texto além da cor (✓, ✕, +, −). Azul e laranja em vez de verde e vermelho nos diffs.
- **Falha e alerta são cores diferentes:** `--err` (vermelho) só para falhas: gate falho, problema de lint com severidade erro e falha ao salvar. Sempre com ícone de ✕ (ou círculo de erro) e uma palavra ("falho", "erro", "Não foi possível salvar"). Alertas que pedem atenção mas não são falha (arquivo não salvo, quebras de linha mistas, nota de tarefa bloqueada, versões divergentes, avisos de lint) continuam em `--warn`. Exceção ao azul e laranja: diffs nunca usam `--err`; adições e remoções seguem azul e laranja.
- **Azul espera pessoa, laranja é problema:** uma nota de revisão ("espera pessoa") e o status "espera pessoa" usam `--acc` (azul), não `--warn`. Laranja fica para o que deu ou pode dar problema. O chip de requisito da lista de tarefas (`TOK-01`) também é azul: os dois se distinguem por ícone e palavra (a nota leva o ícone de pessoa e o próprio texto; o chip de requisito mostra só o ID, em fonte mono, sem ícone).
- **Contraste:** texto mínimo 4.5:1 nos dois temas, inclusive os rótulos pequenos.
- **Bordas de controle:** campos, selects, `Segmented`, checkboxes e rádios usam `--line-strong` (≥ 3:1 sobre `--bg`, `--side`, `--panel`, `--raise` e `--acc-bg`). `--line` fica para divisórias e contornos de painel, que não precisam ser achados para operar.
- **Selects e checkboxes:** são os controles nativos (`select` e `input type="checkbox"`), então o teclado é o da plataforma. O app desenha a caixa (`appearance: none`): fundo `--bg`, borda `--line-strong`, seta do select em `--muted`, checkbox marcado em `--acc` com o tique em `--bg`, desativado com opacidade 0.6. Nenhuma classe tira o anel de foco deles.
- **Foco:** pelo teclado, botões, links, selects e checkboxes mostram o anel de 2 px em `--acc`, 1 px afastado da borda. Campos de texto marcam o foco com a borda em `--acc` e o cursor.
- **Alvos e tamanhos:** todo alvo clicável tem pelo menos 24×24 px. Texto corrido tem no mínimo 12 px; 11 px só em chips e rótulos de seção, sempre com peso médio ou semibold.
- **Abas refletem os arquivos existentes** na spec; arquivos fora do conjunto primário ficam em "outros".
- **Leitura primeiro:** o conteúdo renderizado tem largura máxima de ~736 px; tabelas largas rolam dentro do próprio bloco.
- **Somente leitura é visível:** arquivos gerados por agente e o checkbox desativado mostram um cadeado e dizem o motivo.
- Elementos interativos são `button`, `a` e `input` reais, com `aria-label` em botões só de ícone.

## Fora do wireframe v1

Home sem spec aberta (estado vazio e recentes), modo editar/dividir, command palette, configuração de scan paths e de presets.
