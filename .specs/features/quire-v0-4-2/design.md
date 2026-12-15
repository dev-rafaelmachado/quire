# Design: QUIRE v0.4.2 — decisões técnicas

**Spec:** `spec.md` (mesma pasta)

A numeração continua a do projeto; nada aqui muda um critério de aceite.

## Tech Decisions

- **TD-40 Protocolo MCP escrito sobre `serde_json`, sem o `rmcp` (SKI-56, MCP-01 a MCP-06):** o `quire mcp` precisa de quatro métodos (`initialize`, `ping`, `tools/list`, `tools/call`) de JSON-RPC 2.0, uma mensagem por linha, sobre a entrada e a saída padrão. O SDK oficial em Rust foi avaliado e não entra. Medido com o `rmcp` 3.14.0 (Apache-2.0, MSRV 1.88), `default-features = false`, features `server` e `transport-io`: 63 crates na árvore, cerca de 44 que o `quire-cli` não tem e 13 novos no workspace; liga `tokio/net` (`mio`, `socket2`) sempre, ou seja, código de socket dentro do binário que promete não usar rede; a leitura padrão da entrada não limita o tamanho da linha, e o limite (doc 09) teria de ser escrito por nós de qualquer forma; um servidor mínimo só com ele dá 1.685.872 bytes em release, contra 5.843.320 do `quire-cli` inteiro antes da mudança. A versão própria (`crates/quire-cli/src/mcp.rs`) é síncrona, não acrescenta dependência, lê no máximo 1 MiB por mensagem, recusa resultado acima de 4 MiB e continua depois de uma mensagem inválida. Custo aceito: acompanhar o protocolo à mão. Responde às versões 2024-11-05, 2025-03-26, 2025-06-18 e 2025-11-25; um cliente que só fale uma versão posterior, sem `initialize`, recebe "method not found" e não conecta. Reavaliar o `rmcp` se o servidor passar a precisar de recursos, notificações, tarefas longas ou outro transporte, ou se o SDK deixar de exigir `tokio/net` no modo stdio.
