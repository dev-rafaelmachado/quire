# SPEC-10 — Catálogo de tokens

**Status:** Concluído
**Issue:** [SPEC-10](https://tracker.example/browse/SPEC-10)
**Idioma:** pt-BR

## Problema

O catálogo segue a AD-001, e o código está em `src/catalog.rs:2`. Veja [o design](design.md#arquitetura) e a SPEC-12. Este texto cita TD-12, PRG-02 e BILL-31, que não são requisitos desta spec.

## Histórias de usuário

### P1: Listar tokens ⭐ MVP

1. QUANDO o usuário abre o catálogo ENTÃO o sistema DEVE listar os tokens. <!-- TOK-01 -->
2. QUANDO um token expira ENTÃO o sistema DEVE marcá-lo como expirado. <!-- TOK-02 -->

## Rastreabilidade de requisitos

| Requisito | Tarefas |
| --- | --- |
| TOK-01 | T1 |
| TOK-02 | T2 |
