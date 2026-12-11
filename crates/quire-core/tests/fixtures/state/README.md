# Fixtures de estado (A1b, STA-11)

Pastas de spec sintéticas, uma por preset, lidas por `tests/state.rs`. Cada uma fixa três
saídas independentes: categoria da nota de cada tarefa, `Bloqueios` e tom do `**Status:**`.
O teste também lê cada arquivo com CRLF e espera as mesmas saídas.
