#!/usr/bin/env python3
"""Keep an already enrolled Wi-Fi Direct peer and its virtual interface running."""
import argparse
import importlib.util
import pathlib
import re
import subprocess
import time

spec = importlib.util.spec_from_file_location('link', pathlib.Path(__file__).with_name('wifi-direct-linux.py'))
link = importlib.util.module_from_spec(spec)
spec.loader.exec_module(link)


def physical(device, peer):
    path = link.device_path(device)
    state = link.call(path, 'org.freedesktop.DBus.Properties.Get', link.SERVICE + '.Device', 'State')
    if not re.search(r'\b100\b', state):
        return None
    profile = link.run('nmcli', '-g', 'GENERAL.CON-UUID', 'device', 'show', device)
    actual = link.run('nmcli', '--escape', 'no', '-g', 'wifi-p2p.peer', 'connection', 'show', profile)
    if actual.lower() != peer.lower():
        raise RuntimeError('Interface P2P ocupada por outro vizinho; conexão preservada')
    value = link.call(path, 'org.freedesktop.DBus.Properties.Get', link.SERVICE + '.Device', 'IpInterface')
    match = re.search(r"'([A-Za-z0-9_.:-]+)'", value)
    return match.group(1) if match else None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--peer', required=True)
    parser.add_argument('--device', default='p2p-dev-wlan0')
    parser.add_argument('--address', required=True)
    parser.add_argument('--tun', default='mpmesh0')
    parser.add_argument('--key', required=True)
    parser.add_argument('--overlay', required=True)
    parser.add_argument('--join-existing', action='store_true')
    args = parser.parse_args()
    if not re.fullmatch(r'(?:[0-9a-fA-F]{2}:){5}[0-9a-fA-F]{2}', args.peer):
        parser.error('MAC de vizinho inválido')
    child = None
    current = None
    backoff = 3
    try:
        while True:
            try:
                iface = physical(args.device, args.peer)
                if not iface:
                    if child is not None:
                        child.terminate(); child.wait(); child = None
                    path = link.device_path(args.device)
                    link.call(path, link.SERVICE + '.Device.WifiP2P.StartFind', "{'timeout': <30>}")
                    time.sleep(3)
                    command = ['python3', str(pathlib.Path(__file__).with_name('wifi-direct-linux.py')),
                               'connect', '--device', args.device, '--peer', args.peer]
                    if args.join_existing:
                        command.append('--join-existing')
                    subprocess.run(command, check=True)
                    iface = physical(args.device, args.peer)
                    if not iface:
                        raise RuntimeError('Pareamento ainda sem interface IP')
                if child is None or child.poll() is not None or current != iface:
                    if child is not None and child.poll() is None:
                        child.terminate(); child.wait()
                    child = subprocess.Popen([args.overlay, 'lan', args.address, args.tun, args.key, iface])
                    current = iface
                    print('Iniciando transporte virtual sobre ' + iface, flush=True)
                backoff = 3
                time.sleep(3)
            except (subprocess.SubprocessError, OSError, RuntimeError) as error:
                print('Reconexão pendente: ' + str(error), flush=True)
                time.sleep(backoff)
                backoff = min(backoff * 2, 30)
    finally:
        if child is not None and child.poll() is None:
            child.terminate(); child.wait()


if __name__ == '__main__':
    main()
