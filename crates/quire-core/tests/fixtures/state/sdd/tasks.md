# Tarefas: exemplo de estado

### Fase 1: Base — repo

```
T1 → T2 → T3 → T4 → T5 → T6
```

- [x] T1: Primeira (a1b2c3d) (gate passou, aguardando revisão visual)
- [x] T2: Segunda (b2c3d4e) (Aguardando CI)
- [x] T3: Terceira (c3d4e5f)
- [x] T4: Quarta (d4e5f6a) (medido)
- [ ] T5 (BLOQUEADO: sem acesso): Quinta
- [x] T6: Sexta (e5f6a7b) (medido; orçamento aguardando aprovação do autor)
- [x] T7: Sétima (f6a7b8c) (testes não rodados) (aguardando o pipeline)
