# Rede virtual IPv6 — protótipo Meshat

Branch: `feat/meshat-virtual-network`.

Objetivo de aceite: Linux no Wi-Fi e Droid nos dados móveis trocam **pacotes IPv6
reais**, usando endereços virtuais estáveis. Ping do sistema e HTTP por esses
endereços, não um ping JSON da aplicação.

## Implementação

- `master-overlay mesh IPV6 INTERFACE KEYFILE`: mantém TUN Linux ou utun macOS
  enquanto o Meshat encaminha MPV1 por BLE/LAN/WebRTC/seed. No Android, selecionar
  **Mesh · Bluetooth + internet (via Meshat)**. No Meshat, selecionar
  **Transportar por Bluetooth + internet** em ambos os dispositivos.
  Usa somente loopback UDP 8790 ↔ 8791; a chave permanece no Master.
  O modo Meshat de túnel externo deve ficar desativado para evitar recursão.
  Internet depende de WebRTC conectado ou seed acessível já configurado;
  não provisiona relay nem garante conectividade atravessando todo NAT.
  A interface conserva o endereço quando os carriers caem, mas não há entrega sem caminho.
- `master_program overlay relay BIND KEYFILE`: encaminha pacotes entre os nós.
- `master_program overlay node REMOTE IPV6 INTERFACE KEYFILE`: conecta uma TUN Linux.
- `virtual-network/`: biblioteca usada pelo master_program. O binário auxiliar
  `master-overlay` permite compilar somente o transporte no Orange Pi.
- `android/`: adaptador `VpnService`, instalado como **Master · Rede virtual**,
  separado do chat Meshat. Cria interface de sistema e transporta pacotes via UDP.
- Endereços de teste: Linux `fd7a:115c:a1e0::1`, Droid `fd7a:115c:a1e0::2`.
- Somente `fd7a:115c:a1e0::/64` e o grupo `ff15::1732/128` entram no túnel; sem rota padrão, sem DNS substituído.
- Descoberta Meshat: grupo `ff15::1732`, distribuído aos membros autenticados
  exceto à origem. É o único grupo multicast admitido pelo túnel.
- MTU 1280; IPv6 maior que a MTU não é aceito. O transporte UDP externo pode precisar
  de fragmentação quando a MTU física não comporta a sobrecarga do túnel.

Não substitui nem altera a API HTTP existente do master_program. O data plane IP
é separado do protocolo de envelopes de aplicação. Esta primeira prova usa um
relay explícito; ainda não reutiliza BLE, descoberta do Meshat ou rotas multi-hop.

## Protocolo experimental

Datagrama: `MPV1` (4 bytes), nonce aleatório (12 bytes), AES-256-GCM ciphertext + tag.
O magic é autenticado como AAD. Texto interno: tipo (1 byte), origem IPv6 (16),
destino IPv6 (16), pacote IPv6 (0–1280 bytes).

- 0: registro/keepalive, origem do nó, destino zero, sem pacote.
- 1: pacote IPv6 completo; origem/destino devem coincidir com o cabeçalho interno.
- 2: ACK de registro; origem zero, destino do nó, sem pacote.

Registro a cada 5 segundos, lease de 60 segundos, até 32 nós no relay.
O Android recria o socket se ficar 15 segundos sem resposta autenticada, mantendo
sua interface e IPv6. Contadores da tela medem pacotes de dados, não ACKs.

Chave de grupo: arquivo privado com 64 dígitos hexadecimais (32 bytes aleatórios).
Não adicionar chaves ao Git. Quem possui a chave é membro confiável do experimento:
**não há identidade individual assinada nem proteção contra um membro reivindicar
endereço de outro**. O relay também conhece a chave: não é E2EE contra o relay.
Replay é limitado por cache dos últimos 8192 nonces; não é proteção persistente
após reinício/expiração do cache. Sem auditoria criptográfica ou produção prometida.

## Build e verificação

```sh
cargo test
cargo test --manifest-path virtual-network/Cargo.toml
cargo build --release --manifest-path virtual-network/Cargo.toml
cd android
JAVA_HOME=/usr/lib/jvm/java-21-openjdk ANDROID_HOME="$HOME/Android/Sdk" ./gradlew assembleDebug
```

Os testes Rust cobrem autenticação, adulteração, isolamento de endereços, replay e
encaminhamento UDP real entre sockets locais. `virtual-network/tests/java/CodecProbe.java`
exercita o codec Android/Java contra o relay Rust (compilar junto com OverlayCodec.java,
invocar com host, porta, arquivo de chave). O teste usa pacotes sintéticos, não uma TUN.

## Ativação Linux (sem executar o cliente como root)

```sh
sudo ./scripts/setup-linux-tun.sh "$USER"
./virtual-network/target/release/master-overlay node \
  192.168.100.58:8788 fd7a:115c:a1e0::1 mpmesh0 /caminho/privado/network.key
```

O script cria somente `mpmesh0`, entrega a interface ao usuário indicado, atribui
`fd7a:115c:a1e0::1/64` e instala a rota conectada. Recusa modificar uma interface
preexistente. Endereços do relay e chaves não são hardcoded no cliente Linux.

No Pi, com a mesma chave:

```sh
./master-overlay relay '[::]:8788' /caminho/privado/network.key
```

## Ativação Android

Instale o APK debug, configure relay alcançável pelos dados móveis, endereço virtual
`fd7a:115c:a1e0::2` e chave do grupo. Toque **Conectar rede virtual** e autorize a VPN
na tela do Android. É uma VPN de teste; pode substituir outra VPN já ativa.
Uma notificação persistente indica a execução. **Desconectar** encerra túnel/sockets.
A configuração fica no armazenamento privado do app e o backup Android é desativado.

## Aceite físico

Com Wi-Fi do Droid desligado e dados móveis ligados:

```sh
ping -6 -c 4 fd7a:115c:a1e0::2
curl --noproxy '*' --max-time 10 'http://[fd7a:115c:a1e0::2]:17322/'
```

A porta HTTP 17322 existe só no IPv6 virtual do Droid e responde uma mensagem de
prova. Do Droid, `ping6 fd7a:115c:a1e0::1` deve responder através da TUN Linux.
Registrar resultados reais separadamente: build/testes unitários não provam esse aceite.
Veja os resultados físicos em [virtual-network-evidence.md](virtual-network-evidence.md).

## Conversa visível (demo)

Com o túnel Linux e a VPN Android ativos, execute no Linux:

```sh
python3 scripts/virtual-chat.py
```

Abra `http://127.0.0.1:17324`. No Droid, use a seção **Conversa pela rede
virtual** do app Master. O destino padrão do Linux é `fd7a:115c:a1e0::2`;
o do Droid é `fd7a:115c:a1e0::1`. O navegador acessa somente a interface local;
as mensagens trafegam em UDP IPv6 na porta 17323 dentro do túnel.

Cada mensagem tem ID e confirmação explícita do aplicativo destinatário.
“Aguardando confirmação” não indica entrega; não há retransmissão automática.
Histórico volátil limitado a 100 entradas, mensagens até 800 bytes UTF-8,
deduplicação limitada a 256 IDs recebidos. As duas telas rolam ao atualizar
a conversa. Esta demo é separada do chat Meshat e usa a segurança do túnel.

## Encerramento da demo

- Android: botão **Desconectar**.
- Linux: encerrar o cliente e `sudo ip tuntap del dev mpmesh0 mode tun`.
- Pi: encerrar o processo `master-overlay relay` iniciado para o teste.
- Conversa Linux: encerrar `virtual-chat.py` (fecha HTTP local e UDP virtual).

A TUN Linux é persistente até removida; nenhum serviço systemd é instalado por este
protótipo. Os endereços são configurados manualmente nesta fase: alocação automática,
identidade estável derivada de chaves, integração de carriers e reconvergência são
etapas posteriores à prova de dois dispositivos.

## LAN direta, sem relay (2026-11-05)

```sh
./virtual-network/target/release/master-overlay lan \
  fd7a:115c:a1e0::1 mpmesh0 /caminho/privado/network.key
```

No Android, marque **Wi-Fi local · sem relay** antes de conectar. O campo relay
fica desativado e não é usado nesse modo. O endereço virtual e a chave permanecem.
O cliente Linux `lan` também não recebe endereço de relay.

Os nós anunciam registros autenticados MPV1 em `239.255.77.86:8789`, TTL físico 1,
a cada 2 segundos. Aprendem diretamente os endpoints dos vizinhos com a mesma chave,
com limite de 32 e expiração após 15 segundos sem registro. Pacotes unicast vão
diretamente ao destino; o grupo de descoberta IPv6 é distribuído aos vizinhos.
Pacotes vindos de endpoint não registrado não entram na TUN. Não há eleição de
servidor, relay fixo nem encaminhamento intermediário neste modo: a LAN é full mesh.

O Android protege o socket físico da VPN e mantém um multicast lock enquanto
conectado. Reabre a descoberta se ficar sem vizinhos por 20 segundos. A rede Wi-Fi
precisa permitir comunicação entre clientes e multicast; não é o protocolo
Wi-Fi Direct e ainda usa o ponto de acesso da LAN. BLE, múltiplos saltos e acesso
direto entre redes físicas distintas continuam fora do alcance desta etapa.
