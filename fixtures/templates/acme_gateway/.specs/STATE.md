# Estado do projeto acme_gateway

Decisões do projeto (sintéticas). Cada `AD-xxx` é definido no título, no começo de um item de
lista ou na primeira célula de uma linha de tabela; as outras ocorrências são citações.

## AD-001: tokens de serviço são opacos

Tokens de serviço são guardados com hash e nunca em texto puro.

## Decisões em lista

- **AD-002:** limites de taxa são por cliente, não por IP.
- O cliente da AD-002 é identificado pelo token de serviço.

## Decisões em tabela

| ID | Decisão | Data |
| --- | --- | --- |
| AD-003 | respostas 429 trazem `Retry-After` | 2026-01-12 |
| Revisão | ajusta a AD-002 para clientes internos | 2026-01-20 |

## Notas

Conforme AD-001, nenhum segredo aparece em log.

## AD-001: repetida por engano

Esta seção repete a AD-001 e não deve virar uma segunda decisão.

```text
AD-009 dentro de bloco de código não conta.
```
