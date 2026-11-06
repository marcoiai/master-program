# Wi-Fi Direct sob a LAN virtual

Implementado e validado Linux ↔ Moto g35 em 2026-11-05. O Droid cria um grupo
Wi-Fi Direct; o Linux entra como cliente. Os rádios dos dispositivos sustentam
o enlace, sem roteador externo ou Pi no caminho dos pacotes virtuais.

## Executar

1. No Master Android, selecione **Criar enlace Wi-Fi Direct · sem roteador** e
   conecte. Autorize dispositivos Wi-Fi próximos quando solicitado. O serviço
   cria um grupo ou reutiliza um existente sem assumir propriedade dele.
2. No Linux, `python3 scripts/wifi-direct-linux.py scan`. Confirme nome/MAC do
   Droid; `--device` seleciona outro dispositivo P2P, se necessário.
3. `python3 scripts/wifi-direct-linux.py connect --peer MAC_DO_DROID`.
   No Master, a busca/lista de vizinhos permite iniciar o pareamento pelo Droid.
   Este hardware precisou da entrada explícita no grupo existente; use
   `--join-existing` nesse caso. Essa opção chama `pkexec wpa_cli` e pede
   autenticação administrativa. O perfil não altera rota padrão ou DNS.
4. Depois da conexão, use o nome da interface física mostrado pelo conector:

```sh
./virtual-network/target/release/master-overlay lan \
  fd7a:115c:a1e0::1 mpmesh0 /caminho/privado/network.key p2p-wlan0-1
```

O nome `p2p-wlan0-1` é exemplo, não constante. A TUN `mpmesh0` continua sendo
preparada pelo script de setup. Não execute dois clientes sobre a mesma TUN.
O Android usa a interface retornada por WifiP2pManager, sem fallback silencioso
para o Wi-Fi externo. O Linux seleciona a interface de descoberta pelo argumento.
Os IPv6 virtuais e o chat Meshat permanecem iguais.

## Resultado físico

- Linux anuncia P2P-client/P2P-GO e concorrência managed + P2P. Droid anuncia
  `android.hardware.wifi.direct`, mas não Wi-Fi Aware.
- Grupo criado no Droid em `p2p-wlan0-0`, endereço `192.168.49.1`.
- Linux autenticou via WPS, entrou como cliente em `p2p-wlan0-1` e recebeu
  `192.168.49.172`. `iw ... link` confirmou associação ao SSID DIRECT do Droid.
- A tentativa inicial NetworkManager expirou. `wpa_cli -i p2p-dev-wlan0
  p2p_connect MAC pbc join`, durante a ativação NM, completou a entrada. É preciso
  usar a interface de controle P2P, não `wlan0`.
- `ip route get 192.168.49.1`: dispositivo `p2p-wlan0-1`, origem `192.168.49.172`.
- Linux → IPv6 Droid: 4/4 pings, 0% perda, RTT médio 7.079 ms.
- Droid → IPv6 Linux: 4/4 pings, 0% perda, RTT médio 97.024 ms.
- HTTP via IPv6 virtual respondeu. Meshat mostrou 1 participante virtual.
- O Wi-Fi externo permaneceu conectado para acesso normal do ambiente. O caminho
  do túnel foi selecionado explicitamente na interface P2P; não desligamos o AP
  físico durante este teste. Relay virtual do Pi permaneceu parado.

## Escopo e encerramento

É o primeiro enlace real Wi-Fi Direct, ainda com pareamento explícito. Não é mesh
802.11s, eleição automática de dono de grupo ou encaminhamento entre vários grupos.
Neste grupo, o Droid exerce a função de Group Owner do Wi-Fi Direct; não é um
servidor externo. Perder o dono do grupo ainda exige recriar/renegociar o enlace.

O app remove ao desconectar somente grupos criados pela instância atual. Grupos
reutilizados permanecem sob controle do sistema. Após atualização/encerramento
forçado pode restar um grupo, que a próxima instância reutiliza. Não há retomada
transparente garantida após queda de grupo.

No Linux, `python3 scripts/wifi-direct-linux.py remove --peer MAC` desconecta e
remove somente o perfil criado por esse script. O perfil manual usado no primeiro
ensaio chama-se `master-mesh-p2p`, com autoconnect desativado; para removê-lo:
`nmcli connection down master-mesh-p2p` e `nmcli connection delete master-mesh-p2p`.

## Referências de implementação

- [Android Wi-Fi Direct](https://developer.android.com/develop/connectivity/wifi/wifi-direct)
- [WifiP2pManager](https://developer.android.com/reference/android/net/wifi/p2p/WifiP2pManager)
- [NetworkManager wifi-p2p](https://networkmanager.dev/docs/api/latest/settings-wifi-p2p.html)
