# Instalando o Brainiak — visão multiplataforma

> **Sistemas operativos suportados:** Linux, macOS e Windows são
> plataformas de *release* equivalentes (sibling platforms). O
> `docs/signing-readiness.md` §4 é a matriz normativa; este documento
> cobre a instalação no **Windows** (SmartScreen/ASR) e aponta para os
> guias por OS.

> **Problema:** o Windows marca binários baixados da internet com _Mark-of-the-Web_
> (MotW) e o SmartScreen/ASR bloqueia executáveis **não assinados** ou com pouca
> _reputation_. O Brainiak hoje **não é assinado com Authenticode**, então qualquer
> distribuição por download dispara o aviso "Windows protected your PC".

---

## Matriz de instalação multiplataforma (S105-001)

Nenhum instalador é "o" instalador — cada plataforma tem formatos
equivalentes, todos assinados (minisign + SHA-256 publicado; assinatura
nativa onde disponível). Matriz completa e normativa:
[`docs/signing-readiness.md` §4](signing-readiness.md#4-release-engineering--platform-matrix-s105-001);
variantes por produto no
[`product-independence-catalog.yaml`](architecture/product-independence-catalog.yaml).

| Plataforma | Formatos de distribuição | Assinatura |
|---|---|---|
| **Linux** | `tar.gz` (portátil), `.deb` | minisign + SHA-256 |
| **macOS** | `.pkg` (instalador), `.app` (bundle) | minisign ou Apple `codesign` + SHA-256 |
| **Windows** | MSIX (empacotado), `exe`/MSI (NSIS) — variantes, não padrão | minisign + Authenticode/Azure Trusted Signing + SHA-256 |

O canal de atualização (S105-005) é **strict por plataforma**: um host
Linux nunca recebe, nem é resolvido silenciosamente, para um artefato
Windows (e vice-versa).

## Instalação no Windows — SmartScreen & ASR

### Opção 1 (recomendada): instalador oficial — já contorna o SmartScreen

O instalador oficial agora remove o MotW automaticamente após verificar o SHA-256:

```powershell
irm https://brainiak-landing.vercel.app/install.ps1 | iex
```

O que ele faz:

1. Baixa o `brainiak.exe` do site oficial
2. Verifica o hash SHA-256 (integridade — prova que o binário não foi tamperado)
3. Instala em `%LOCALAPPDATA%\Programs\brainiak`
4. **`Unblock-File`** — remove o Zone.Identifier (MotW) para o SmartScreen não disparar
5. Adiciona ao PATH do usuário

Se ainda assim o SmartScreen aparecer em alguma execução posterior, clique em
**"More info" → "Run anyway"** (o aviso é informativo, não destrutivo).

### Opção 2: Scoop (gerenciador de pacotes — sem SmartScreen)

O Scoop remove MotW de binários baixados automaticamente:

```powershell
scoop bucket add brainiak https://brainiak-landing.vercel.app/scoop
scoop install brainiak
```

> O bucket está hospedado no próprio site — a URL acima funciona como bucket Git
> ou pode ser apontada diretamente ao JSON via `scoop install
https://brainiak-landing.vercel.app/scoop/brainiak.json` (instalação direta).

### Opção 3: unblock manual (para quem baixou o .exe direto)

Se você baixou o `brainiak.exe` pelo browser e o SmartScreen bloqueou:

```powershell
# No PowerShell (não precisa de admin — o arquivo está no seu perfil)
Unblock-File -Path "$env:LOCALAPPDATA\Programs\brainiak\brainiak.exe"
```

Ou via GUI: botão direito no arquivo → **Propriedades** → marcar **"Unblock"** → OK.

### Opção 4: MSIX/MSI do desktop (Tauri) — variante Windows

O instalador desktop (.msi/.exe NSIS do GitHub Releases) **também não é assinado**
e o SmartScreen vai bloquear. Mesmo contorno: "More info" → "Run anyway", ou
desbloquear o arquivo antes:

```powershell
Unblock-File -Path "$env:USERPROFILE\Downloads\brainiak-desktop-setup.exe"
```

---

### ASR corporativo: "Access is denied" mesmo sem MotW

Em máquinas gerenciadas por empresa (Intune/GPO), o **Defender Exploit Guard ASR**
pode bloquear o `brainiak-desktop.exe` com `Access is denied` mesmo com ACL correta
e sem Mark-of-the-Web. Isso acontece pela regra
**"Block executable files unless they meet a prevalence, age, or trusted list criterion"**
(GUID `01443614-cd74-433a-b99e-2ecdc07bfc25`): o filtro avalia o **hash** do binário
e nega `FILE_EXECUTE`/`FILE_READ_DATA` no `CreateProcess`, independentemente das permissões NTFS.

### Como confirmar que é ASR (diagnóstico)

```powershell
# 1. Procurar o evento de bloqueio (regra 01443614 = prevalence block)
Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-Windows Defender/Operational'; Id=1121} -MaxEvents 10 |
  Where-Object { $_.Message -match 'brainiak' } |
  Select-Object TimeCreated, Message

# 2. Listar regras ASR ativas
Get-MpPreference | Select-Object -ExpandProperty AttackSurfaceReductionRules_Ids

# 3. Teste definitivo: copiar o binário para uma máquina SEM política corporativa.
#    Se executar lá, o bloqueio é 100% política do Defender (não é bug do app).
```

Assinatura clássica de bloqueio ASR por hash: **ACLs idênticas entre dois binários
na mesma pasta, um executa e o outro nega leitura+execução, com evento 1121 no log.**

### Como resolver

1. **Exceção por hash no Defender/Intune (pedido ao IT)** — forneça:
   - O hash SHA256: `Get-FileHash brainiak-desktop.exe -Algorithm SHA256`
   - O GUID da regra: `01443614-cd74-433a-b99e-2ecdc07bfc25`
   - A evidência: CLI executa, desktop nega com evento 1121, mesmas ACLs/pasta/usuário
2. **Code-signing Authenticode** — binário assinado com reputação é aceito pela
   trusted list da regra (ver seção abaixo; Azure Trusted Signing é o caminho recomendado).
3. **Não funciona**: `Unblock-File`, remover MotW, ACL, env var — o bloqueio é no
   filtro do kernel, não no arquivo.

> **Nota**: a CLI (`brainiak.exe`) pode funcionar normalmente na mesma máquina se o
> hash dela já atingiu prevalência ou está na lista de exceções — o ASR avalia cada
> binário isoladamente.

---

### Por que o SmartScreen bloqueia? (explicação técnica)

O filtro **SmartScreen** checa duas coisas:

1. **Assinatura Authenticode** — o Brainiak não tem certificado de code-signing.
2. **Reputation** — arquivos novos com poucos downloads têm "reputation" zero.

Sem certificado, **todo binário novo** dispara o aviso — não é um bug do Brainiak,
é o comportamento padrão do Windows para software não assinado.

### Caminho definitivo (produção): assinar com Authenticode

Para eliminar os avisos permanentemente:

| Opção                                       | Custo         | Efeito                                                              |
| ------------------------------------------- | ------------- | ------------------------------------------------------------------- |
| **Certificado OV** (ex.: Sectigo, DigiCert) | ~$200-400/ano | Assina; reputation cresce com downloads                             |
| **Certificado EV**                          | ~$300-600/ano | Reputation instantânea (SmartScreen não alerta desde o 1º download) |
| **Azure Trusted Signing**                   | ~$10/mês      | Assinatura gerenciada pela Microsoft; integra com GitHub Actions    |

Com certificado em mãos, o GitHub Actions assinaria assim (Azure Trusted Signing):

```yaml
- uses: azure/trusted-signing-action@v0
  with:
    azure-tenant-id: ${{ secrets.AZURE_TENANT_ID }}
    azure-client-id: ${{ secrets.AZURE_CLIENT_ID }}
    azure-client-secret: ${{ secrets.AZURE_CLIENT_SECRET }}
    endpoint: https://eus.codesigning.azure.net/
    trusted-signing-account-name: brainiak
    certificate-profile-name: brainiak-signing
    files: target/release/brainiak.exe
```

Para o Tauri (`tauri.conf.json`):

```json
"bundle": {
  "windows": {
    "certificateThumbprint": null,
    "digestAlgorithm": "sha256",
    "timestampUrl": "http://timestamp.digicert.com",
    "azureSigning": true,
    "azureSigningOptions": { ... }
  }
}
```

> O Tauri tem suporte nativo ao Azure Trusted Signing desde v2 — o caminho mais
> barato e automatizável para projetos open-source.

### Sobre "baixo tempo de vida" do certificado

Se você já tem um certificado com validade curta (ex.: 3 meses de um
self-signed), o SmartScreen **não** o trata melhor por ter mais tempo — o que
importa é: (a) ser Authenticode (não self-signed — Windows não confia em
certificados autoassinados para code signing), e (b) **acumular reputation** com
downloads. Um certificado EV resolve a reputation instantaneamente; um OV demora
algumas semanas de distribuição.

---

### Checklist rápido (novo PC Windows)

```powershell
# 1. Instalar (contorna SmartScreen automaticamente)
irm https://brainiak-landing.vercel.app/install.ps1 | iex

# 2. Abrir NOVO terminal (PATH só vale em sessões novas)

# 3. Verificar instalação
brainiak doctor

# 4. Iniciar os serviços
brainiak api                                    # REST :7747
brainiak mcp start --transport http --port 7748 # MCP :7748
```
