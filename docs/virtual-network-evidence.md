# Evidência do protótipo físico

Validação em 2026-11-04, branch `feat/meshat-virtual-network`.

## Comprovado

- Relay Rust no Orange Pi, UDP 8788.
- Linux com TUN `mpmesh0`, IPv6 `fd7a:115c:a1e0::1`.
- Moto g35 com VpnService, IPv6 `fd7a:115c:a1e0::2`.
- Ambos no Wi-Fi: ping IPv6 do Linux ao Droid, 4 enviados/4 recebidos,
  perda 0%, RTT mínimo/médio/máximo 8.060/12.046/15.285 ms.
- HTTP real via endereço virtual, após corrigir a leitura dos cabeçalhos no
  servidor Android: `curl --noproxy '*' --max-time 8
  'http://[fd7a:115c:a1e0::2]:17322/'` terminou com código 0 e resposta
  `master_program: Droid alcançado pela rede virtual`.
- Testes Rust do transporte: 3 unitários e 1 integração passaram.
- Codec Java interoperou com relay Rust local e com o relay físico no Pi.
- Build do master_program e APK debug concluídos; APK instalado no Droid.

## Aceite entre redes diferentes

- Droid: `wlan0 DOWN`, `sipa_eth8 UP` com IPv4 e IPv6 da operadora;
  `tun0` manteve `fd7a:115c:a1e0::2/64`.
- Linux: `wlan0 UP`, `192.168.100.13/24`; `mpmesh0 UP`,
  `fd7a:115c:a1e0::1/64`.
- Linux → Droid: 4/4 pings IPv6, perda 0%, RTT mínimo/médio/máximo
  50.572/62.258/88.867 ms.
- HTTP Linux → Droid via `http://[fd7a:115c:a1e0::2]:17322/`: código de
  saída 0 e resposta `master_program: Droid alcançado pela rede virtual`.
- Droid → Linux: `adb shell ping6 -c 4 -W 2 fd7a:115c:a1e0::1`,
  4/4 respostas, perda 0%, RTT mínimo/médio/máximo 51.858/73.803/133.910 ms.
  Neste Android o comando é `ping6`, pois `ping -6` não é suportado.
- O endereço virtual permaneceu igual entre os testes Wi-Fi e dados móveis.
  Não foi medida a interrupção durante a troca, portanto isso não comprova
  continuidade sem perda de pacotes.

O controle global `mobile_data=1` não foi aceito como evidência de conexão móvel:
o aparelho tem dois SIMs e os controles por assinatura estavam desligados.
Após a troca feita pelo usuário, as interfaces físicas acima confirmaram dados
móveis ativos e Wi-Fi desligado. O USB foi usado para controle e execução do
ping reverso; os pacotes do túnel usaram UDP via relay no Orange Pi.

O aceite de dois dispositivos em redes diferentes foi atingido com relay
explícito. Não foi validado transporte BLE nem operação sem relay.

## Conversa visível — 2026-11-05

- APK atualizado instalado e interface Linux em `http://127.0.0.1:17324`.
- Duas mensagens digitadas no Droid apareceram no histórico do Linux.
- Mensagem de demonstração Linux → Droid apareceu no histórico Android.
- Ambos os históricos exibiram confirmação “recebido no destino”.
- Evidência cruzada: histórico `/state` no Linux e texto da UI Android via
  UI Automator; não apenas confirmação de envio local.
- Droid continuou com `wlan0 DOWN`, interface móvel `sipa_eth8 UP` e
  `tun0 fd7a:115c:a1e0::2/64`.
- Build Android e compilação sintática Python passaram; `git diff --check`
  sem erros. A validação física cobriu mensagens e ACKs Java ↔ Python.

## Sem relay do Pi — LAN direta — 2026-11-05

- Linux: `master-overlay lan`, sem argumento de relay; Wi-Fi `192.168.100.13`.
- Droid: modo `lan`, Wi-Fi `192.168.100.18`; mesmos IPv6 virtuais ::1 e ::2.
- Processo `master-overlay relay` do Pi encerrado; porta UDP 8788 sem listener.
  O Pi permaneceu ligado, com outros serviços antigos; só o relay virtual foi parado.
- Linux → Droid: 4/4 pings, perda 0%, RTT médio 10.493 ms.
- Droid → Linux: 4/4 pings, perda 0%, RTT médio 31.378 ms.
- HTTP pelo IPv6 do Droid respondeu normalmente, sem Pi.
- Meshat exibiu 1 vizinho virtual e recebeu eventos nativos de `fd7a:115c:a1e0::1`.
- Testes Rust: 4 unitários e 1 integração, incluindo expiração, multicast, fonte
  não registrada, replay e chave inválida. Build Android passou.

Isso elimina a dependência do Pi para estes dispositivos na mesma LAN Wi-Fi.
Não comprova operação BLE, sem ponto de acesso ou dados móveis ↔ Wi-Fi sem relay.

## Enlace próprio Wi-Fi Direct — 2026-11-05

Ver [wifi-direct.md](wifi-direct.md): grupo criado pelos rádios do Droid e Linux,
sem roteador externo no transporte do túnel. Ping IPv6 4/4 em cada sentido,
HTTP funcionando e ping Meshat em 23 ms durante isolamento de UDP comum/BLE no
Droid. Eventos virtuais chegaram de ::1 a ::2 (16 no teste isolado). Transportes
legados foram restaurados após a verificação. Pareamento ainda explícito.
