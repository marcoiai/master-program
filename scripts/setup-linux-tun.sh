#!/bin/sh
set -eu
if [ "$(id -u)" != 0 ]; then echo 'Execute com sudo, informando o usuário dono da interface.' >&2; exit 1; fi
owner=${1:?Uso: sudo ./scripts/setup-linux-tun.sh usuario}
uid=$(id -u "$owner")
address=${2:-fd7a:115c:a1e0::1}
if ip link show mpmesh0 >/dev/null 2>&1; then echo 'mpmesh0 já existe; não alterei a interface.' >&2; exit 1; fi
ip tuntap add dev mpmesh0 mode tun user "$uid"
trap 'ip tuntap del dev mpmesh0 mode tun' EXIT
ip link set dev mpmesh0 mtu 1280 multicast on up
ip -6 address add "$address/64" dev mpmesh0 nodad
ip -6 route add ff15::1732/128 dev mpmesh0
trap - EXIT
ip -6 address show dev mpmesh0
