# Formato da pasta de spec (preset `exban`)

Notas para quem implementa os parsers. Todos os exemplos são sintéticos. O núcleo do Quire não depende deste formato: ele só descreve o que o preset `exban` reconhece.

## Onde ficam

```
<repo>/.specs/features/<issue-key-em-minusculas>-<slug>/
  spec.md  design.md  tasks.md  summary.md  validation.md  gates.jsonl  lessons.jsonl  [outros .md]
<repo>/.specs/STATE.md          # opcional: decisões do projeto (AD-xxx)
```

- O nome da pasta é `<chave>-<slug>` em minúsculas (ex.: `acme-142-service-tokens`). A chave da issue (`ACME-142`) se extrai do prefixo por regex `^([a-z]+-\d+)-`.
- A mesma pasta pode existir em várias worktrees do mesmo repo (`<raiz>/.worktrees/<branch>/<repo>/.specs/...`), com conteúdo igual ou divergente.
- Nem toda spec tem todos os arquivos: uma spec em andamento pode não ter `validation.md` nem `lessons.jsonl`.

## Metadados: cabeçalho em negrito, sem frontmatter

As primeiras linhas de `spec.md` e `summary.md` carregam metadados como `**Chave:** valor`:

```markdown
# ACME-142 — Título da spec

**Status:** Concluído, aguardando revisão · 7 de 7 fases · 28/28 tarefas · verificação full PASS
**Issue:** [ACME-142](https://tracker.example/browse/ACME-142)
**Idioma:** pt-BR
```

O cabeçalho é o bloco de campos `**Chave:** valor` (também aceito `**Chave**: valor`) logo depois do título `# …`, com linhas em branco permitidas entre o título e o bloco. O bloco termina na primeira linha em branco depois dos campos, no próximo título (`#`, `##`, …) ou na primeira linha que não seja um campo; linhas `**Chave:**` mais abaixo no arquivo não fazem parte do cabeçalho. A URL base do tracker vem do link da issue.

## `tasks.md`

````markdown
### Fase 1: Nome da fase — repo

```
T1 → T2 → T3
```

- [x] T1: Título da tarefa (a1b2c3d)
- [x] T2: Outra tarefa (e4f5a6b)
- [ ] T3: Tarefa pendente
````

- Linha de tarefa: `- [ ]` ou `- [x]`, id `T<n>`, `:`, título, e opcionalmente o hash curto do commit entre parênteses no fim.
- Depois do título vêm, opcionalmente, um ou mais hashes curtos entre parênteses (`(a1b2c3d)` ou `(a1b2c3d, e4f5a6b)`) e, depois deles, uma nota entre parênteses, como `(gate passou, aguardando revisão visual)`. O parser separa os hashes e a nota do título. Um parêntese que não vem depois de um hash continua no título (`CI (Linux e Windows)`). Uma anotação entre o id e os dois-pontos (`T4 (aguardando CI):`) também é lida como nota.
- Fases: cabeçalhos `### Fase <n>: <título>` (com sufixo opcional ` — <repo>`). O bloco de código logo abaixo é o diagrama de dependência em ASCII (`T1 → T2`; fases paralelas usam várias linhas).
- Detalhamento: seções `### T<n>: <título>` com campos em negrito: `**What**`, `**Onde**`, `**Depende de**`, `**Reuses**`, `**Requirement**` (IDs separados por vírgula), `**Tools**`, `**Pronto quando**` (lista), `**Testes**`, `**Gate**` (`fase`, `final`, `e2e`).
- O progresso é contado nas linhas de checkbox. Tarefas de fases de correção podem ter ids fora de ordem (ex.: `T26` entre `T20` e `T21`).

## `summary.md`

- Cabeçalho de metadados (acima), seção `## Em uma frase`.
- Tabela de progresso gerada por script entre marcadores:

```markdown
<!-- progress:start -->
| Fase | Repositório | Tarefas |
|---|---|---|
| 1: Fundações | repo | 5/5 ✓ |
<!-- progress:end -->
```

- `## Onde parou`: lista de campos (`Fase / tarefa`, `Concluídas`, `Em andamento`, `Próximo passo`, `Bloqueios`, `Arquivos sem commit`, `Branch / worktree`).
- `## Journal`: uma entrada por linha, `- AAAA-MM-DD [HH:MM] · <ator> · <texto>`, em ordem cronológica. Atores vistos: `planejamento`, `dev`.

## `spec.md`: IDs de requisito

- Histórias `### P1: título ⭐ MVP`, com critérios numerados em estilo `QUANDO … ENTÃO o sistema DEVE …`.
- Cada critério termina com um comentário HTML com o id: `<!-- CCR-02 -->`. Padrão de id: `[A-Z]{2,5}-\d{2}`.
- Seções fixas usadas pelo outline: Fontes, Problema, Objetivos, Fora do escopo, Premissas e perguntas em aberto, Histórias de usuário, Casos de borda, Rastreabilidade de requisitos, Critérios de sucesso.

## `validation.md`

- Cabeçalho `## Validação: <nome> - PASS ✅` (ou FAIL).
- Tabela de critérios: `| ID | Resultado da spec | Evidência | Status |`, onde a evidência cita `arquivo:linha`.
- Seções `## Sensor de discriminação` (tabela de mutações: `arquivo:linha`, mutação, critério, resultado), `## Casos de borda`, `## Gates`, `## Não verificado`.

## `gates.jsonl` (somente leitura)

Um objeto JSON por linha, append-only:

```json
{"ts":"2026-11-04T13:50:51Z","repo":"gateway","level":"fase","cmd":"yarn typecheck && yarn jest","cwd":"/home/dev/projects/.worktrees/ACME-142/gateway","head":"4ebd9b01f38d","exit":0,"status":"pass","duration_s":96.6,"tail":[]}
```

- `level`: `fase`, `final` ou `e2e`. `status`: `pass` ou `fail`. `head`: sha do commit testado (liga o gate às tarefas pelo hash curto). `tail`: últimas linhas de saída, normalmente só preenchidas em falhas.

O resultado de cada linha é calculado pelo Quire a partir de `status` e `exit`, com uma regra única para a aba Gates, as tarefas e a cadeia de evidência. `status` é comparado sem diferenciar maiúsculas, sem os espaços das pontas, e `""` conta como ausente:

| `status` | `exit` | Resultado |
| --- | --- | --- |
| `fail` | qualquer | falho |
| qualquer | diferente de 0 | falho |
| `pass` | 0 ou ausente | aprovado |
| ausente | 0 | aprovado |
| ausente | ausente | desconhecido |
| outro valor | 0 | aprovado |
| outro valor | ausente | desconhecido |

O último gate é o de **data válida** mais recente (`ts` em RFC 3339; sem fuso, lido como UTC). Empate é resolvido pela posição no arquivo, a linha de baixo vence. Uma linha sem data válida fica na posição em que aparece, logo depois da linha anterior. "Por nível" usa a mesma regra dentro de cada `level`. Linha inválida ou truncada fica fora dos totais e aparece no aviso com o número da linha.

## `lessons.jsonl` (somente leitura)

```json
{"ts":"2026-11-04T16:25:37Z","feature":"acme-142-service-tokens","signal":"ac_gap","source":"spec.md:233","text":"…","scope":"integration/concurrency"}
```

- `signal`: `ac_gap`, `gate_fail`, `spec_precision_gap`, entre outros. `source` pode ser `arquivo:linha`, caminho de código ou um id de requisito (`KEY-08`).

## Estado e atenção

**Status da convenção:** aprovada pelo autor em 2026-12-10 (A1a da v0.4), sem mudanças. "Testes não rodados" e "fechamento pendente" ficam em `other`; não há categoria `unverified` nesta versão. O parser do núcleo (A1b) usa exatamente o que está aqui.

A fila "Precisa de mim" lê três fontes de texto livre. Esta seção diz o que o Quire entende em cada uma e o que ele **não** tenta adivinhar. Tudo o que não casa com a convenção fica visível como texto, sem virar sinal.

### Fontes

| Fonte | Onde | Unidade |
| --- | --- | --- |
| Nota de tarefa | `tasks.md`: parênteses depois dos hashes (`(a1b2c3d) (nota)`) ou entre o id e os dois-pontos (`T4 (nota):`) | tarefa |
| Bloqueios | `summary.md`, lista `## Onde parou`, campo `Bloqueios` | spec |
| Status | cabeçalho de `spec.md` ou `summary.md`, campo `**Status:**` | spec |

### Comparação

Antes de casar uma frase, o texto passa por: minúsculas, acentos removidos (`revisão` = `revisao`), espaços repetidos viram um, CRLF vira LF. Uma nota pode ter vários trechos separados por `;`; cada trecho é classificado e a tarefa fica com a categoria de maior precedência. O texto original é sempre preservado e mostrado.

### Categorias da nota de tarefa

| Categoria | Quer dizer | Frases reconhecidas (já normalizadas) | Vira sinal? |
| --- | --- | --- | --- |
| `blocked` | bloqueio explícito | `bloqueado`, `bloqueada`, `impedido`, `blocked` | sim (`blocked`) |
| `review` | espera uma pessoa | `aguardando … revisao`, `pendente … revisao`, `aguardando … aprovacao`, `aguardando … teste … manual`, `a mao`, `aguardando … autor`, `aguardando teste`, `awaiting … review`, `awaiting … approval`, `by hand` | sim (`awaiting-review`) |
| `ci` | espera uma máquina | `aguardando … ci`, `aguardando … pipeline`, `aguardando … build`, `aguardando … tag`, `aguardando … release`, `falta … ci`, `awaiting … ci` | não; aparece em "Esperando outra coisa" |
| `other` | qualquer outra coisa | `gate passou`, `medido`, frases não previstas | não; texto visível no detalhe |

`…` é qualquer texto dentro do mesmo trecho (sem cruzar `;`). Exemplo sintético: `(gate passou, aguardando revisão visual)` é um só trecho e cai em `review`; `(medido; orçamento aguardando aprovação do autor)` tem dois trechos, `other` e `review`, e a tarefa fica `review`.

**Precedência** quando há vários trechos: `blocked` > `review` > `ci` > `other`. Quem precisa da pessoa vem antes de quem espera a máquina; o bloqueio explícito vem antes de tudo porque o agente parou.

**Tarefa sem nota:** nenhuma categoria. Tarefa concluída sem commit registrado não gera sinal; o detalhe mostra "não verificável".

**Notas de verificação:** `testes não rodados` e `fechamento pendente` aparecem em tarefas concluídas e ficam em `other` nesta versão (visíveis, sem sinal), por decisão do autor em 2026-12-10. Não há categoria `unverified`.

### Bloqueios

| O campo diz | Resultado |
| --- | --- |
| vazio, `nenhum`, `nenhuma`, `nada`, `none`, `sem bloqueio`, `n/a`, `-`, `—` | sem bloqueio |
| uma dessas palavras seguida de pontuação ou de complemento (`nenhum. Falta revisar X`, `nenhum para o código`) | sem bloqueio; o complemento aparece como observação |
| qualquer outro texto | bloqueio, com o texto |
| campo ausente, sem `## Onde parou` ou sem `summary.md` | **desconhecido** (nunca "sem bloqueio") |

O campo pode vir como `- **Bloqueios:** …` ou `- Bloqueios: …`. Vale a primeira ocorrência na lista. O complemento que conta como observação começa com `.`, `;`, `,` ou `:`, ou com uma destas palavras: `para`, `no`, `na`, `nos`, `nas`, `for`, `in`. Por isso `nenhum bloqueio real` é lido como bloqueio; quem escreve assim pode acrescentar a frase ao vocabulário (abaixo).

### Status do cabeçalho

O tom do chip vem do vocabulário do preset. Só o primeiro trecho antes de ` · ` é avaliado.

| Tom | Frases reconhecidas |
| --- | --- |
| concluído (ok) | `concluido`, `concluida`, `aprovado`, `verificado`, `publicado`, `revisado pelo …`, `done`, `verified` |
| espera pessoa (revisão) | `revisao`, `review`, `aguardando teste`, `agente-concluiu` |
| parado (bloqueio) | `bloqueado`, `blocked`, `agente-parou` |
| em andamento ou pausado | `em andamento`, `em execucao`, `implementando`, `pausado`, `in progress`, `paused` |
| neutro | qualquer outro, com o rótulo visível "não reconhecido" |

Precedência: parado > espera pessoa > concluído > em andamento ou pausado. Exemplo sintético: `pausado, agente-concluiu` fica em "espera pessoa" (um só trecho, duas frases); já `pausado · agente-concluiu` fica em "em andamento ou pausado", porque o trecho depois de ` · ` não é avaliado.

### Estender o vocabulário

O vocabulário vem do preset e pode ser estendido no `config.toml`, por preset ou por projeto (o mais específico vence; uma regra inválida vira aviso do lint de config e não afeta as outras):

```toml
[presets.exban.state.note]          # blocked, review, ci
review = ["aguardando homologacao"]
ci = ["aguardando … deploy"]

[presets.exban.state.status]        # stopped, review, done, active
done = ["entregue"]

[presets.exban.state.blockers]
none = ["nenhum bloqueio"]

[projects.meu-projeto.state.note]
blocked = ["travado"]
```

As frases são comparadas já normalizadas e casam como palavras contidas no trecho: cada parte começa e termina em fronteira de palavra (um `s` de plural no fim é aceito), então `ci` não casa dentro de `decisao` e `bloqueado` casa com `bloqueados`. `…` (ou `...`) na frase é qualquer texto do mesmo trecho. Uma frase nova não muda a precedência. A mesma frase escrita no projeto e no preset fica só na categoria do projeto. Chave desconhecida ou frase vazia vira aviso do lint de config (`unknown_state_key`, `invalid_phrase`) e as outras entradas continuam valendo.

### Frases recomendadas

Para quem escreve specs, inclusive as skills dos agentes. O Quire aceita outras; estas são as que ele sempre entende:

- Esperando pessoa: `(aguardando revisão visual)`, `(aguardando aprovação do autor)`, `(aguardando teste manual)`.
- Esperando máquina: `(aguardando CI)`.
- Parado: `(bloqueado: <motivo>)`, e o mesmo motivo em `Bloqueios`.
- Sem bloqueio: `**Bloqueios:** nenhum`. Observações vão depois de um ponto: `nenhum. <observação>`.
- Informativo, sem sinal: `(gate passou)`, `(medido)`.

### Cobertura do inventário

Levantado em 2026-12-10 por `scripts/state-inventory.py`, que lê só as pastas indicadas e imprime só contagens, sem caminhos nem texto. Corpus A: as specs do próprio Quire. Corpus B: um conjunto privado de specs no formato `exban`, fora de qualquer repositório; daqui só saem as contagens abaixo.

| | Corpus A | Corpus B |
| --- | --- | --- |
| `summary.md` lidos | 3 | 52 |
| `tasks.md` lidos | 3 | 47 |
| pastas ilegíveis | 0 | 0 |
| tarefas concluídas com hash | 51 | 1291 |
| tarefas concluídas sem hash | 0 | 58 |
| tarefas pendentes | 31 | 3 |

**Notas de tarefa por categoria (tarefas):**

| Categoria | Corpus A | Corpus B |
| --- | --- | --- |
| `review` | 28 | 0 |
| `ci` | 1 | 0 |
| `blocked` | 0 | 0 |
| `other` | 0 | 6 (todas do tipo "testes não rodados" ou "fechamento pendente") |
| sem nota | 53 | 1346 |

No corpus A, 3 trechos informativos (`medido`, `gate … passaram`) caíram em `other`, mas a tarefa ficou `review` pelo outro trecho da mesma nota. No corpus B as notas são raras: o estado vem do `**Status:**` e dos gates, não das tarefas.

**Bloqueios (specs):**

| Resultado | Corpus A | Corpus B |
| --- | --- | --- |
| sem bloqueio (palavra simples) | 1 | 8 |
| sem bloqueio com observação | 0 | 12 |
| bloqueio com texto | 2 | 3 |
| desconhecido (campo ausente) | 0 | 29 |

Mais da metade do corpus B não tem o campo. Conferido à parte: nenhum desses arquivos usa outro formato de campo (sem negrito, tabela ou título); em 9 deles a palavra "bloqueio" só aparece no meio de frases. Por isso "desconhecido" é um estado próprio e nunca vira "sem bloqueio".

**Status do cabeçalho (specs):**

| Tom | Corpus A | Corpus B |
| --- | --- | --- |
| espera pessoa | 2 | 26 |
| concluído | 1 | 7 |
| pausado | 0 | 6 |
| parado | 0 | 2 |
| não reconhecido | 0 | 2 |

**Erros encontrados na conferência manual, por categoria:** concluído deixava de casar plurais (`concluídas`) e `revisado pelo …`; corrigido antes destas contagens. Nenhum erro conhecido em `review`, `ci`, `blocked` e Bloqueios depois da correção. A conferência foi feita por quem escreveu as regras: falso negativo só aparece no uso real (semana de aceite da v0.4).

## Referências cruzadas que o app deve resolver

- `arquivo:linha` (em validation, lessons, "Fontes"): abre no editor na linha, relativo à raiz do repo da instância.
- Ids de requisito (`CCR-02`): spec ↔ `Requirement` das tasks ↔ evidência no validation.
- Hash curto nas tasks e `head` nos gates: commit.
- `AD-xxx`: decisões em `.specs/STATE.md`.
- Chaves de issue de outras specs (`ACME-170`): links entre specs, possivelmente de outro projeto.
