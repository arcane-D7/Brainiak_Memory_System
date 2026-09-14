Ran terminal command: Get-WinEvent -LogName "Microsoft-Windows-Windows Defender/Operational" -MaxEvents 200 -ErrorAction SilentlyContinue | Where-Object { $_.Id -eq 1121 } | Sort-Object TimeCreated | ForEach-Object { "===== $($_.TimeCreated) ID=$($_.Id) ====="; $_.Message } | Out-String -Width 200

Aqui estão todos os logs de bloqueio. Vou organizar por relevância:

## 🔴 Bloqueios do Brainiak (regra ASR de prevalência)

**Regra:** `01443614-CD74-433A-B99E-2ECDC07BFC25` = "Block executable files from running unless they meet a prevalence, age, or trusted list criterion"

### 1. Hoje 14:11 — `brainiak.exe` v0.3.1 (instalação via install.ps1)
```
Microsoft Defender Exploit Guard has blocked an operation that is not allowed by your IT administrator.
 ID: 01443614-CD74-433A-B99E-2ECDC07BFC25
 Detection time: 2026-09-14T13:11:00.647Z
 User: DENNEMEYER\mfreitas
 Path: C:\Users\mfreitas\AppData\Local\Programs\brainiak\brainiak.exe
 Process Name: C:\Program Files\WindowsApps\Microsoft.PowerShell_7.6.5.0_x64__8wekyb3d8bbwe\pwsh.exe
 Security intelligence Version: 1.459.204.0
 Engine Version: 1.1.26080.3
 Product Version: 4.18.26080.3
```
Este é o bloqueio da etapa 5/5 do install.ps1 (`brainiak init`).

### 2. Hoje 13:45 — `brainiak.exe` v0.3.1 (cópia manual)
```
Microsoft Defender Exploit Guard has blocked an operation that is not allowed by your IT administrator.
 ID: 01443614-CD74-433A-B99E-2ECDC07BFC25
 Detection time: 2026-09-14T12:45:37.308Z
 User: DENNEMEYER\mfreitas
 Path: C:\Users\mfreitas\AppData\Local\Programs\brainiak\brainiak.exe
 Process Name: C:\Program Files\WindowsApps\Microsoft.PowerShell_7.6.5.0_x64__8wekyb3d8bbwe\pwsh.exe
 Security intelligence Version: 1.459.204.0
```
Este é o bloqueio do meu teste `--version` após copiar o v0.3.1 manualmente.

### 3. Hoje 10:04 — `brainiak.exe` + `brainiak-desktop.exe` (varredura do Defender ATP)
```
Microsoft Defender Exploit Guard has blocked an operation that is not allowed by your IT administrator.
 ID: 01443614-CD74-433A-B99E-2ECDC07BFC25
 Detection time: 2026-09-14T09:04:23.259Z
 User: NT AUTHORITY\SYSTEM
 Path: C:\Users\mfreitas\AppData\Local\Programs\Brainiak\brainiak-desktop.exe
 Process Name: C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe
 Parent Commandline: ...DataCollection\8839.16685300.0.16685300-f8c8ffbe8abad62c9ee2ee38b06bf26edb5be29d\3fa4876e-...ps1
```
```
 Detection time: 2026-09-14T09:04:27.099Z
 User: NT AUTHORITY\SYSTEM
 Path: C:\Users\mfreitas\AppData\Local\Programs\Brainiak\brainiak.exe
 Process Name: C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe
 (mesmo Parent Commandline de DataCollection)
```

> ⚠️ Estes dois são particularmente interessantes: foram gerados pelo próprio **Defender ATP fazendo uma varredura de coleta de dados** (script `DataCollection\...ps1` rodando como SYSTEM às 10:04 da manhã) — e mesmo a varredura oficial da Microsoft foi bloqueada pela regra ao tentar tocar nos seus binários. Note o detalhe: o path está com `Brainiak` (B maiúsculo) — case-insensitive, mesmo arquivo.

## ⚪ Bloqueios não relacionados (outra regra)

Os eventos das 10:44 e 11:02 são de outra regra (`9E6C4E1F-...` = bloquear roubo de credenciais do LSASS envolvendo `svchost.exe` sob usuário `LOCAL SERVICE`) — ruído normal do ambiente corporativo, **nada a ver com o brainiak**.

## Resumo para o IT

- **Regra:** ASR `01443614-CD74-433A-B99E-2ECDC07BFC25` (prevalência/idade/trusted list)
- **Arquivos bloqueados:** `brainiak.exe` (v0.3.1, hash `E6C07754…`) e `brainiak-desktop.exe` (v0.3.0)
- **Pasta:** `brainiak`
- **Evidência forte:** até a varredura oficial do Defender ATP (SYSTEM, 10:04) foi bloqueada ao tocar nesses arquivos — prova que não é comportamento do usuário, é a regra barrando o hash.
