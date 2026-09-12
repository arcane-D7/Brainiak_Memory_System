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

## ETAPA 6b — Verificar atualizações
Execute `brainiak update` (só checa; com --install baixa e instala).
Se houver versão nova, informe o usuário antes de instalar.
### Opt-in de crash reporting (pergunte ao usuário)
Pergunte: "Você quer ativar relatórios anônimos de falhas para ajudar a melhorar o Brainiak?"
Explique: envia apenas panics e erros 5xx do gateway, com versão do SO, modelo da CPU, RAM e versão do Brainiak. NUNCA conteúdo de memória, arquivos do workspace ou chaves de API. Desativado por padrão.
Se o usuário aceitar: brainiak telemetry --enabled true
Se recusar ou não responder: não faça nada (já está desativado).

## ETAPA 6c — Modelo de embedding (se o usuário pedir)
Liste as receitas disponíveis com:
  brainiak model catalog --filter embedding
Cada receita inclui `download:` (URL do artefato) e `setup:` (passo a passo).
Fluxo mais simples (GGUF + llama.cpp):
  1. Baixe o GGUF da URL `download:` do recipe qwen3-embedding-0.6b-gguf-q4-k-m
  2. Sirva com: llama-server --embedding --model <arquivo> --port 8080
  3. Registre: brainiak model add --id embeddings --base-url http://127.0.0.1:8080/v1
Alternativa sem download: qualquer endpoint OpenAI-compatible (Ollama em
http://127.0.0.1:11434/v1, LM Studio, OpenRouter etc) — registre com `brainiak model add`.

## ETAPA 7 — Dashboard (navegador — não requer o desktop)
O dashboard web já vem com a instalação do install.ps1 (pasta dashboard/ ao lado do brainiak.exe).
Como `brainiak api` já está rodando (ETAPA 3), valide:
  GET http://127.0.0.1:7747/  → deve retornar HTML (a SPA do dashboard)
Se retornar HTML, informe ao usuário:
  "O dashboard está pronto! Abra http://127.0.0.1:7747 no seu navegador."
Se NÃO retornar HTML (pasta dashboard ausente), baixe manualmente:
  Invoke-WebRequest -Uri "https://brainiak-landing.vercel.app/downloads/brainiak-dashboard-v0.3.0.zip" -OutFile "$env:TEMP\brainiak-dash.zip"
  (SHA256 esperado = 772857353A3DB90EC19D4CC7ED5B244CA69669282DAC8F869AEA54B05E792C18)
  $dest = Join-Path $env:LOCALAPPDATA "Programs\brainiak\dashboard"
  Expand-Archive -Path "$env:TEMP\brainiak-dash.zip" -DestinationPath $dest -Force
Depois reinicie `brainiak api` e valide de novo.
(NOTA: este dashboard via navegador NÃO é afetado pelo bloqueio ASR do brainiak-desktop.exe —
 o ASR bloqueia executáveis por hash, não páginas servidas pelo CLI que já está liberado.
 O app desktop nativo (Tauri) continua disponível via MSI/NSIS para quem puder instalá-lo.)

## ETAPA 8 — Configuração com o usuário (primeira conexão)
Na PRIMEIRA conexão do sistema completo, pergunte ao usuário (de uma vez só):
  1. "Qual pasta de projeto você quer indexar?"
  2. "Quer que a API do Brainiak inicie sozinha quando ligar o computador? (auto-start)"
  3. "Quer ativar relatórios anônimos de falhas? (padrão: não)"

Com as respostas:

a) Workspace (resposta 1):
  brainiak workspace create --id <nome-curto> --root <caminho-da-pasta>
  brainiak index rebuild --workspace <nome-curto>
Reporte o resultado (files/symbols indexados).

b) Auto-start (resposta 2):
  Se SIM: brainiak service install --api
  Se NÃO: não faça nada (padrão é off).
  Verifique com: brainiak service status

c) Telemetria (resposta 3):
  Se SIM: brainiak telemetry --enabled true
  Se NÃO: não faça nada (padrão é off).

d) Tudo fica registrado em ~/.brainiak/brainiak.json (JSON com comentários,
  estilo settings.json do VS Code). Mostre o arquivo ao usuário e explique
  que ele pode editar manualmente — autoStartApi, autoStartMcp, bind, mode.

e) Se já existia um DB órfão (reinstalação / máquina nova com backup),
  rode `brainiak db info` e mostre ao usuário (workspaces, datas — nada
  sensível). Pergunte: "Este é o seu banco anterior?" Se sim, peça a API key
  antiga e rode: brainiak db adopt --api-key <chave-antiga>

## ETAPA 9 — Registrar MCP no VS Code
Adicione ao settings do VS Code (mcp.json) a entrada:
{
  "mcpServers": {
    "brainiak": {
      "url": "http://127.0.0.1:7748/mcp/rpc",
      "headers": { "Authorization": "Bearer <CHAVE_DA_ETAPA_4>" }
    }
  }
}
Crie o arquivo se não existir, em %APPDATA%\Code\User\mcp.json
(ou o equivalente do VS Code variant que o usuário usa).
Informe que é preciso reiniciar o VS Code para os tools aparecerem.

IMPORTANTE (evita "MCP offline"): se o usuário respondeu SIM ao auto-start
da API (Etapa 8b), diga ao usuário que o servidor sobe no login do Windows e
fica disponível o tempo todo. Se respondeu NÃO, avise que o servidor só está
online enquanto `brainiak api` estiver rodando — e que o VS Code pode mostrar
o MCP offline depois de reiniciar a máquina se ele esquecer de subir o server.

Ao final, imprima um resumo com: versão instalada, serviços ativos (portas),
chave API (só os primeiros 8 caracteres), workspace criado e status do MCP.
```

---

## O que o Agent fará automaticamente

| Etapa | Ação                 | Resultado                                    |
| ----- | -------------------- | -------------------------------------------- |
| 1     | `irm \| iex`         | binário instalado + SmartScreen desbloqueado |
| 2     | `--version`          | confirma instalação                          |
| 3     | `brainiak api`       | REST API na :7747                            |
| 4     | `brainiak api-key`   | chave Bearer (criptografada em repouso)      |
| 5     | `brainiak mcp start` | MCP server na :7748                          |
| 6     | doctor / checks      | validação de saúde                           |
| 7     | dashboard            | app nativo ou instrução de upgrade           |
| 8     | workspace create     | indexação do projeto do usuário              |
| 9     | mcp.json             | integração com o IDE                         |

## Notas importantes

- **Etapa 8 é interativa por design**: o agente precisa perguntar a pasta do
  workspace, auto-start e telemetria — nunca assuma as respostas.
- **A chave da Etapa 4** é sensível. O prompt instrui o agente a imprimir só
  os primeiros 8 caracteres no resumo final.
- **Se o usuário já tiver Brainiak**, o instalador é idempotente (sobrescreve
  o binário, preserva workspaces e memórias em ~/.brainiak). Use
  `brainiak db info` + `brainiak db adopt --api-key <chave>` para reconectar.
- **brainiak.json** (`~/.brainiak/brainiak.json`) é o arquivo de config
  editável manualmente (JSONC estilo VS Code): autoStartApi, autoStartMcp,
  api.bind, api.mode, mcp.transport, mcp.port, telemetry.crashReports.
- **Auto-start e consistência do MCP**: quando autoStartApi está ativo, o
  servidor sobe no login do Windows e o MCP no VS Code não fica offline
  entre reinícios. Quando desativado, o servidor existe só durante a sessão.
