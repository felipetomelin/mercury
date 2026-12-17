# Assinatura do catálogo remoto (SUP-03)

## Estado e ação humana realmente necessária

O cliente agora exige HTTPS **e** Ed25519. A tabela **de produção** `TRUSTED_KEYS`
em `src/detect/manifest_update/signing.rs` está propositalmente vazia. Nenhuma
chave/secret de produção foi criada. Enquanto ela estiver vazia, não há fetch do
catálogo e Mercury usa manifests embutidos (ou overrides locais explícitos).
Configurar somente um mirror ou um hash em `latest.json` não habilita confiança.

O dono precisa autorizar/provisionar uma chave Ed25519, guardar uma cópia privada
em armazenamento seguro, cadastrar o secret GitHub e revisar a pública que será
embutida num novo binário. NÃO envie PEM privado no chat, issue, log ou commit.
A autorização para implementar o protocolo NÃO foi interpretada como autorização
para gerar/cadastrar uma chave real. Um agente pai pode fazer essas operações
somente com autorização específica e ferramenta/destino seguro confirmado;
não se presume que um vault de logins suporte geração, arquivos PEM ou exportação
para GitHub. Os comandos abaixo são instruções para essa etapa supervisionada,
não evidência de que ela foi executada.

## Protocolo mínimo sobre os assets atuais de GitHub Releases

Assets planos existentes continuam iguais:

- `agent-detection-index.toml`: catálogo TOML schema 1; cada agente tem `sha256`
  obrigatório dos bytes do seu manifest;
- `agent-detection-<agente>.toml`: manifests TOML existentes;
- **novo** `agent-detection-index.toml.sig`: objeto JSON UTF-8 com EXATAMENTE
  `schema_version`, `epoch`, `version`, `issued`, `expires`, `signature`.

`schema_version` é 1. Os quatro números restantes são inteiros `u64`; epoch e
version são positivos. `issued`/`expires` são Unix seconds UTC; issued não pode
estar no futuro, expires deve ser maior que o relógio e que issued; validade
máxima 31 dias. O publisher usa 7 dias por padrão. `signature` é Base64 padrão,
com padding, de uma assinatura Ed25519 de 64 bytes, **sem prehash**.

A mensagem canônica é a concatenação dos seguintes bytes, nesta ordem:

```text
ASCII("mercury-agent-catalog-v1\n")
ASCII(decimal(epoch) + "\n")
ASCII(decimal(version) + "\n")
ASCII(decimal(issued) + "\n")
ASCII(decimal(expires) + "\n")
bytes EXATOS do arquivo agent-detection-index.toml
```

Os decimais são sem sinal, zeros iniciais, espaços ou separadores. A primeira
linha fixa o domínio e schema. Não há serialização/reordenação de TOML/JSON
para assinar. Não normalize CRLF, não remova BOM ou newline final, não regrave
o catálogo depois de assinar. JSON pode ser reformatado sem alterar valores.
A assinatura liga os bytes exatos do índice, caminhos e hashes dos manifests,
versão monotônica, epoch e validade. `latest.json`/SHA256SUMS seguem publicados
para compatibilidade, mas NÃO são uma raiz de autenticidade para o catálogo.

O cliente busca a URL existente em `src/update.rs` (GitHub Releases latest),
mais `.sig` para a prova, e os paths relativos do índice. O override
`MERCURY_AGENT_DETECTION_MANIFEST_CATALOG_URL` também exige a mesma prova e
chaves embutidas: não há exceção HTTP/file para mirror. cURL usa `-q` antes das
outras opções (ignora `.curlrc`), `--proto =https`, `--proto-redir =https`;
HTTPS→HTTPS é permitido, HTTPS→HTTP/file/FTP não. TLS normal permanece ativo.
Catálogo e cada payload têm limite de 256 KiB. A validação usa `ring 0.17.14`
(Ed25519), já presente no lock via rustls; só foi acrescentada a dependência
direta, sem nova implementação criptográfica nem nova árvore de dependências.

## 1. Gerar chave real — SOMENTE após autorização, fora do repositório

Requisitos: OpenSSL **3**, Python 3, GitHub CLI autenticado com acesso ao repo.
O `/usr/bin/openssl` do macOS pode ser LibreSSL e não serve para estes comandos.
No macOS com Homebrew já instalado:

```bash
OPENSSL=/opt/homebrew/opt/openssl@3/bin/openssl
"$OPENSSL" version
```

Em Linux use `OPENSSL=openssl` após confirmar OpenSSL 3. Não instale ferramentas
ou gere chaves no runner para depois copiá-las sem supervisão. Em uma máquina
confiável, com disco protegido, sem shell tracing (`set +x`):

```bash
set +x
umask 077
KEY_DIR="$HOME/.local/share/mercury-catalog-signing"
install -d -m 700 "$KEY_DIR"
test ! -e "$KEY_DIR/epoch-1.pem"
"$OPENSSL" genpkey -algorithm ED25519 -out "$KEY_DIR/epoch-1.pem"
chmod 600 "$KEY_DIR/epoch-1.pem"
"$OPENSSL" pkey -in "$KEY_DIR/epoch-1.pem" -pubout -out "$KEY_DIR/epoch-1.pub.pem"
"$OPENSSL" pkey -in "$KEY_DIR/epoch-1.pem" -pubout -outform DER -out "$KEY_DIR/epoch-1.pub.der"
```

Guardar backup privado em um vault/secret manager que suporte arquivos/chaves;
confirmar recuperação e permissões antes de depender da chave. Não apagar a
única cópia. Arquivo PEM privado é sem senha porque o runner precisa operá-lo;
sua proteção é a custódia, permissões, disco e GitHub secret.

## 2. Extrair pública e embutir no cliente

Este comando lê **só a pública DER**, valida o cabeçalho Ed25519 SPKI e imprime
a declaração Rust com os 32 bytes corretos (não usar o PEM/DER inteiro como raw):

```bash
python3 - "$KEY_DIR/epoch-1.pub.der" <<'PY'
import pathlib, sys
b = pathlib.Path(sys.argv[1]).read_bytes()
prefix = bytes.fromhex("302a300506032b6570032100")
assert len(b) == 44 and b.startswith(prefix), "not Ed25519 SPKI"
raw = b[len(prefix):]
print('const TRUSTED_KEYS: &[(u64, &[u8])] = &[(1, &[')
print(', '.join(f'0x{x:02x}' for x in raw))
print('])];')
PY
"$OPENSSL" dgst -sha256 "$KEY_DIR/epoch-1.pub.der"
```

Revisar fingerprint por canal confiável. Substituir APENAS a declaração sob
`#[cfg(not(test))]` em `signing.rs` pela pública revisada. Manter a separação
`cfg(test)`; **jamais copiar a pública sintética de testes para produção**.
Recompilar/testar e distribuir o novo binário por release normal revisada.
O epoch é a associação estática exata chave→epoch: chave de epoch 1 não pode
se promover para epoch 2. `MIN_EPOCH` deve ser elevado quando epochs antigos
forem revogados. Pública não é secret; deve ficar no código e revisão.

## 3. Cadastrar GitHub secret e variável (nomes exatos)

No diretório do repo, usando a chave real aprovada fora dele:

```bash
gh secret set MERCURY_CATALOG_SIGNING_KEY_PEM --repo felipetomelin/mercury < "$KEY_DIR/epoch-1.pem"
gh variable set MERCURY_CATALOG_SIGNING_EPOCH --repo felipetomelin/mercury --body 1
gh secret list --repo felipetomelin/mercury
gh variable get MERCURY_CATALOG_SIGNING_EPOCH --repo felipetomelin/mercury
```

Apenas o cadastro via stdin lê a privada; não usar `--body "$(cat privada)"`,
argumentos literais, `cat` para logs ou clipboard. `secret list` verifica nome,
não exporta valor. Proteja acesso de escrita/admin, tags de release e alterações
em `.github/workflows/release.yml`/publisher; secret não protege contra um
workflow autorizado que o exfiltre. Se desejar um GitHub Environment com aprovação,
configure-o explicitamente e vincule o job antes de mover o secret para ele;
o job atual usa o **repository secret**, não um environment presumido.

O workflow gera o índice, depois assina, depois calcula SHA256SUMS e publica
`dist/*` como antes. Sem secret a etapa emite warning e não cria `.sig`; clientes
endurecidos permanecem no catálogo embutido. Com secret presente e epoch ausente,
chave inválida ou erro de assinatura, a etapa FALHA (não publica silenciosamente
um catálogo inseguro). A PEM só existe em diretório temporário privado, arquivo
0600, removido em `finally` pelo context manager; não entra em `dist/`, cache
ou artifact. A variável da PEM é removida do ambiente herdado pelo OpenSSL.
Um processo morto à força/runner comprometido ainda exige controles do runner;
remoção não é promessa de apagamento físico seguro.

`version` no workflow = `GITHUB_RUN_ID * 1000 + GITHUB_RUN_ATTEMPT` (attempt <1000).
Cada execução nova/retry ganha sequência crescente dentro daquele run; rerodar
um run antigo depois de um mais novo NÃO é mecanismo de rollback. Use um novo
run para publicar recuperação. Relógio UTC do publisher/cliente precisa correto.

## 4. Publisher manual e validade

A partir do root, depois de preparar a pública e secret reais:

```bash
mkdir -p dist
python3 scripts/release/manifest.py catalog --dir dist
# Escolher uma sequência numérica > a última publicada no MESMO epoch.
# Não reutilizar 7: é somente a versão da fixture sintética.
python3 scripts/release/catalog_signing.py \
  --catalog dist/agent-detection-index.toml \
  --key-file "$KEY_DIR/epoch-1.pem" --epoch 1 --version "$CATALOG_VERSION" \
  --openssl "$OPENSSL"
python3 scripts/release/manifest.py sums --dir dist
```

`CATALOG_VERSION` deve ser definido pelo operador; não há valor real inventado
neste guia. `--issued` e `--expires` opcionais permitem datas Unix explícitas;
sem eles usa agora e +7 dias. `--key-env NOME` é alternativa a `--key-file` e
recebe o **nome**, nunca a PEM no argv. Publique índice, `.sig` e todos os
manifests como assets da MESMA release (manter draft até o conjunto completo).
O workflow já faz isso. Renovação precisa nova version mesmo se as regras não
mudarem. Para evitar fallback por expiração, renovar antes de 7 dias ou escolher
validade explícita <=31 dias. Indisponibilidade/expiração nunca habilita HTTP ou
assinatura opcional. O verificador recusa assinatura ausente, desconhecida,
malformada, expirada, issued futuro, conteúdo alterado e payload com hash errado.

## 5. Cache, downgrade, rotação e rollback

`state_dir()/agent-detection/catalog-proof.json` guarda o índice e a assinatura;
`remote/<agente>.toml` guarda os payloads. Na carga/reload a prova é revalidada
com as públicas embutidas, relógio e hash do payload. Arquivos legados sem prova
ou alterados não são ativados. Regras locais explícitas continuam precedendo o
remoto. Todos os downloads são preparados/validados antes de alterar arquivos;
crash/erro de I/O entre commits pode provocar fallback ao embutido (nunca mistura
bytes não autenticados como se fossem válidos).

A prova autenticada local é o piso `(epoch, version)`; menor é recusado, igual só
com os mesmos bytes canônicos (inclusive validade). Uma prova expirada ainda
serve como piso para impedir rollback, mas nunca como autorização de carga.
Versão de manifest menor que a anterior autenticada, ou igual com bytes diferentes,
é recusada; o loader mantém também a precedência da versão embutida. Manifest
mais de dois dias no futuro é recusado. Cache legado envenenado não estabelece piso.
A expiração é checada na carga/reload e nos updates. Regras remotas já compiladas
guardam o deadline autenticado: a sondagem compara somente o relógio e, ao expirar,
recarrega uma vez para o embutido (ou para uma prova renovada válida). Não há I/O
nem verificação criptográfica a cada sondagem normal.

Limite explícito: não há armazenamento monotônico resistente ao dono local.
Apagar/alterar a prova ou reinstalar perde o piso local; uma versão antiga ainda
válida e assinada por uma chave aceita pode ser replayada dentro da sua validade.
Relógio local confiável e custódia da chave são premissas. Para revogar uma chave
ou impor um piso novo a instalações limpas, distribuir binário revisado com novo
`MIN_EPOCH` e remover as públicas comprometidas. Não prometer proteção contra
admin local que pode trocar o próprio binário/clock ou remover todo o estado.

**Rotação planejada:** gerar epoch 2 supervisionado, extrair/revisar pública,
publicar cliente com ambas as públicas e `MIN_EPOCH=1`, cadastrar a nova privada
no MESMO secret e variável epoch=2, publicar catálogo epoch 2. Clientes que já
aceitaram epoch 2 recusam voltar ao 1. Clientes antigos sem pública 2 falham
fechados/usam embutido; coordenar atualização antes da troca. Após a transição,
publicar cliente com somente pública 2 e `MIN_EPOCH=2`, retirar a chave antiga
do secret manager conforme política de retenção. Não reutilizar epoch.

**Comprometimento:** revogar secret, corrigir acesso/workflow e distribuir novo
binário com epoch mínimo novo e pública nova; apenas subir version com a chave
comprometida NÃO recupera confiança. Sem binário novo, a chave antiga continua
uma raiz aceita por clientes antigos.

**Rollback de regras:** publicar o conteúdo corrigido com versão de manifest
MAIOR e nova version de catálogo, assinando novamente no epoch atual. Nunca baixar
versão nem apagar o piso para fazer o rollback passar. Se for preciso retornar
imediatamente ao embutido, publicar catálogo autenticado vazio com version nova
ou distribuir um cliente sem chaves; não tornar a assinatura opcional. Não
reverter para binário anterior a este hardening como estratégia de segurança.

## Testes sem segredo real

`tests/fixtures/catalog-signing/SYNTHETIC-ONLY-ed25519.pem` usa seed pública
`00..1f`, explicitamente marcada como fixture; jamais usá-la em produção. O
`.sig` golden foi produzido pelo publisher Python/OpenSSL e é verificado em Rust
por ring. Os testes Rust geram assinaturas só com esse seed sintético (`cfg(test)`).

```bash
source /Users/ftomelin/.hermes/cache/security-audit/env.sh
cargo test -p mercury --bin mercury detect::manifest --locked --offline -- --test-threads=1
OPENSSL=/opt/homebrew/opt/openssl@3/bin/openssl python3 -m unittest scripts/release/test_catalog_signing.py
cargo fmt --all --check
cargo clippy -p mercury --all-targets --locked --offline -- -D warnings
git diff --check
```

Esses comandos de ambiente são específicos deste checkout de auditoria; CI normal
usa o toolchain do repo e OpenSSL 3 do runner. Gates externos continuam dispensados,
não PASS. Execução real de secrets/GitHub Release/rotação não foi feita nos testes.

Referências primárias consultadas para o uso das APIs (não são uma auditoria
externa de toda a biblioteca):

```text
https://docs.rs/ring/0.17.14/ring/signature/
https://docs.openssl.org/3.0/man1/openssl-pkeyutl/
https://curl.se/docs/manpage.html
```
