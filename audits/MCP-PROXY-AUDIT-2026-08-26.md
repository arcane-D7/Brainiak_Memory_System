# Brainiak MCP Proxy Audit

**Data:** 2026-08-26
**Problema:** VS Code reportava `primary unreachable` ao entrar em proxy mode para `127.0.0.1:7748`.
**Resultado:** corrigido e validado.

## Causa raiz

`C:\Users\mafsc\.brainiak\mcp.lock` continha o PID `73292`. Esse PID ainda pertencia a `chrome.exe`, mas não a uma instância Brainiak, e nenhum processo escutava em `127.0.0.1:7748`. O MCP interpretava qualquer PID vivo como primária e encaminhava as mensagens para uma porta fechada.

Durante o teste concorrente também foi identificado que o proxy não encaminhava `BRAINIAK_MCP_TOKEN`, causando `invalid API key` quando a primária estava corretamente autenticada.

## Fixes aplicados

1. A eleição agora confirma que o PID do lock pertence a `brainiak.exe` ou `brainiak-mcp.exe` no Windows.
2. A entrada em proxy mode exige resposta bem-sucedida de `http://127.0.0.1:7748/health`.
3. Locks com PID reutilizado, processo incompatível ou backend ausente são tratados como `stale or mismatched` e substituídos.
4. O proxy encaminha o mesmo `BRAINIAK_MCP_TOKEN` no header `Authorization: Bearer ...`.
5. O módulo auxiliar `transport/stdio.rs` e seu proxy foram alinhados à mesma regra.
6. A documentação de troubleshooting foi atualizada.

## Validação

| Cenário                                          | Resultado                          |
| ------------------------------------------------ | ---------------------------------- |
| Lock apontando para PID vivo de `chrome.exe`     | PASS, assumiu primária             |
| Backend `7748` fechado com lock incompatível     | PASS, não entrou em proxy          |
| Handshake stdio `initialize` após recuperação    | PASS                               |
| Segunda instância com primária Brainiak saudável | PASS, proxy encaminhou resposta    |
| Proxy com token compartilhado                    | PASS                               |
| `cargo clippy -p brainiak-mcp -- -D warnings`    | PASS                               |
| `cargo test -p brainiak-mcp`                     | PASS, `269 + 6 + 47 + 1` testes    |
| Health check oficial                             | PASS, `1455` Rust e `62` dashboard |

## Estado final

O lock de teste foi removido, nenhuma primária MCP de teste permanece ativa e o CLI local foi recompilado/instalado com a correção. O VS Code pode iniciar múltiplos clientes: apenas uma primária mantém `7748`; instâncias adicionais usam proxy autenticado quando a primária está realmente saudável.
