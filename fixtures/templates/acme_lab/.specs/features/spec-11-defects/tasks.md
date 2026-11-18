# SPEC-11 — Tarefas

### Fase 1: Única — acme_lab

```
T1 → T2 → T3 → T4
```

- [x] T1: Aceitar
- [x] T2: Recusar
- [ ] T3: Descartar
- [ ] T4: Avisar

## Detalhamento das tarefas

### T1: Aceitar

**What**: Aceitar a entrada válida.
**Depende de**: nenhuma
**Requirement**: DEF-01, DEF-09
**Pronto quando**:

- Aceita

---

### T2: Recusar

**What**: Recusar a entrada inválida.
**Depende de**: T9
**Requirement**: DEF-02
**Pronto quando**:

- Recusa

---

### T3: Descartar

**What**: Descartar ao cancelar.
**Depende de**: T2
**Pronto quando**:

- Descarta

---

### T4: Avisar

**What**: Avisar a repetição.
**Depende de**: T3
**Requirement**: DEF-01
