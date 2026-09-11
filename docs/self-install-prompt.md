# Self-Install Prompt — Brainiak via Agent

> Copie o prompt abaixo e cole no chat do seu agente de coding (GitHub Copilot,
> Cursor, Claude Code, etc). O agente fará a instalação, configuração e
> validação completa do Brainiak automaticamente.

---

## 📋 O Prompt (copie daqui para baixo)

```text
Instale e configure o Brainiak Memory System neste computador. Siga EXATAMENTE
esta sequência e me reporte o resultado de cada etapa:

## ETAPA 1 — Instalação
Execute no PowerShell:
  irm https://brainiak-landing.vercel.app/install.ps1 | iex
Isso baixa o brainiak.exe (verifica SHA-256, remove o Mark-of-the-Web para o
SmartScreen não bloquear), instala em %LOCALAPPDATA%\Programs\brainiak e adiciona
ao PATH. Se o comando `brainiak --version` não funcionar no terminal atual, o PATH
só vale em novos terminais — use o caminho completo
"%LOCALAPPDATA%\Programs\brainiak\brainiak.exe" nas etapas seguintes.

## ETAPA 2 — Verificação
Execute `brainiak --version` e reporte a versão.

## ETAPA 3 — Iniciar o servidor API
Execute em background: brainiak api
Aguarde ~3 segundos e valide que a porta 7747 responde:
  GET http://127.0.0.1:7747/api/v1/health  → deve retornar status ok.

## ETAPA 4 — API key
Execute `brainiak api-key` para obter a chave Bearer. Guarde-a: todas as
chamadas REST precisam do header `Authorization: Bearer <chave>`.
(NOTA: a chave é armazenada criptografada em ~/.brainiak/auth.db; o comando
retorna o valor em texto para uso imediato.)

## ETAPA 5 — MCP server para este IDE
Execute em background:
  brainiak mcp start --transport http --port 7748 --api-key <CHAVE_DA_ETAPA_4>
Valide: GET http://127.0.0.1:7748/health deve responder ok.

## ETAPA 6 — Doctor (validação completa)
Se existir o comando `brainiak doctor`, execute e reporte o resultado.
Caso não exista nesta versão, valide manualmente:
  - porta 7747 responde (API)
  - porta 7748 responde (MCP)
  - diretório ~/.brainiak existe com auth.db

## ETAPA 7 — Dashboard (app desktop)
O dashboard nativo requer o brainiak-desktop. Verifique se existe:
  where.exe brainiak-desktop
Se existir, execute `brainiak dashboard` (abre o app nativo com o dashboard).
Se NÃO existir, baixe e instale o instalador FULL (tudo-em-um: backend + CLI + Terminal + dashboard, tudo no PATH):
  Invoke-WebRequest -Uri "https://brainiak-landing.vercel.app/downloads/brainiak-desktop-setup-v0.3.0-x64-setup.exe" -OutFile "$env:TEMP\brainiak-desktop-setup.exe"
  (Opcional, verifique integridade: SHA256 esperado = 84AA7C4E14B83BCA941DFCDFACA7B97CDF4A6A2F5E11E449F076320DEACE3585)
  Unblock-File "$env:TEMP\brainiak-desktop-setup.exe"
  Start-Process "$env:TEMP\brainiak-desktop-setup.exe" -ArgumentList "/S" -Wait
O instalador silencioso (/S) instala automaticamente CLI + Terminal + desktop (modo full).
Depois valide de novo: `where.exe brainiak-desktop` deve encontrar o binário,
e `brainiak dashboard` abre a interface.
Alternativa (só o app desktop, sem CLI/Terminal no PATH): https://brainiak-landing.vercel.app/downloads/brainiak-desktop-0.3.0-x64_en-US.msi

### Se `brainiak dashboard` falhar com "Access is denied"
Em máquinas corporativas, o Defender ASR (regra 01443614-cd74-433a-b99e-2ecdc07bfc25,
"Block executables by prevalence") pode bloquear o brainiak-desktop.exe POR HASH —
o Unblock-File NÃO resolve (o bloqueio não vem do Mark-of-the-Web).
Diagnostique:
  Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-Windows Defender/Operational'; Id=1121} -MaxEvents 10 |
    Where-Object { $_.Message -match 'brainiak' } | Select-Object TimeCreated, Message
Se houver evento 1121 citando brainiak-desktop:
  1. Informe ao usuário: "O bloqueio é da política de segurança corporativa (ASR por hash),
     não do Brainiak. A CLI funciona porque o hash dela já tem prevalência; o desktop é
     binário novo e está bloqueado."
  2. Gere o pedido para o IT com: SHA256 do binário (Get-FileHash), GUID da regra
     (01443614-cd74-433a-b99e-2ecdc07bfc25) e a evidência do evento 1121.
  3. Continue o setup sem o dashboard nativo — API (:7747) e MCP (:7748) funcionam 100%
     sem ele. Você pode verificar o estado via REST: GET http://127.0.0.1:7747/api/v1/health

## ETAPA 8 — Workspace
Pergunte ao usuário: "Qual pasta de projeto você quer indexar?"
Com a resposta:
  brainiak workspace create --id <nome-curto> --root <caminho-da-pasta>
  brainiak index rebuild --workspace <nome-curto>
Reporte o resultado (files/symbols indexados).

## ETAPA 9 — Registrar MCP no VS Code
Adicione ao settings do VS Code (mcp.json) a entrada:
{
  "mcpServers": {
    "brainiak": {
      "url": "http://127.0.0.1:7748/mcp",
      "headers": { "Authorization": "Bearer <CHAVE_DA_ETAPA_4>" }
    }
  }
}
Crie o arquivo se não existir, em %APPDATA%\Code\User\mcp.json
(ou o equivalente do VS Code variant que o usuário usa).
Informe que é preciso reiniciar o VS Code para os tools aparecerem.

Ao final, imprima um resumo com: versão instalada, serviços ativos (portas),
chave API (só os primeiros 8 caracteres), workspace criado e status do MCP.
```

---

## O que o Agent fará automaticamente

| Etapa | Ação | Resultado |
|---|---|---|
| 1 | `irm \| iex` | binário instalado + SmartScreen desbloqueado |
| 2 | `--version` | confirma instalação |
| 3 | `brainiak api` | REST API na :7747 |
| 4 | `brainiak api-key` | chave Bearer (criptografada em repouso) |
| 5 | `brainiak mcp start` | MCP server na :7748 |
| 6 | doctor / checks | validação de saúde |
| 7 | dashboard | app nativo ou instrução de upgrade |
| 8 | workspace create | indexação do projeto do usuário |
| 9 | mcp.json | integração com o IDE |

## Notas importantes

- **Etapa 8 é interativa por design**: o agente precisa perguntar qual pasta
  indexar — não dá para adivinhar.
- **A chave da Etapa 4** é sensível. O prompt instrui o agente a imprimir só
  os primeiros 8 caracteres no resumo final.
- **Se o usuário já tiver Brainiak**, o instalador é idempotente (sobrescreve
  o binário, preserva workspaces e memórias em ~/.brainiak).
