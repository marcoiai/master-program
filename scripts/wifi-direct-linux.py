#!/usr/bin/env python3
"""Discover/connect a Wi-Fi Direct peer through NetworkManager without default-route changes."""
import argparse
import os
import shutil
from pathlib import Path
import re
import subprocess
import time

SERVICE = 'org.freedesktop.NetworkManager'


def control_socket(device, paths=None):
    if paths is None:
        paths = [line.split()[-1] for line in Path('/proc/net/unix').read_text().splitlines()[1:]
                 if len(line.split()) >= 8]
    sockets = [Path(path) for path in paths if Path(path).parent.name == 'wpa_supplicant']
    exact = [path for path in sockets if path.name == device]
    candidates = exact or [path for path in sockets
                           if path.name.startswith('p2p-dev-') and len(path.name) > 8
                           and device.startswith(path.name)]
    if len(candidates) != 1:
        raise RuntimeError('Socket P2P ausente ou ambíguo para ' + device)
    return str(candidates[0].parent), candidates[0].name


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def diagnostics(device, peer):
    # Opt in by creating this private file beside the script before running.
    destination = Path(__file__).with_name('p2p-diagnostic.log')
    if not destination.is_file():
        return
    commands = [['nmcli', '-f', 'GENERAL', 'device', 'show', device]]
    try:
        directory, control = control_socket(device)
        helper = shutil.which('wpa_cli') or '/usr/sbin/wpa_cli'
        commands += [[helper, '-p', directory, '-i', control, 'status'],
                     [helper, '-p', directory, '-i', control, 'p2p_peer', peer]]
        chunks = [time.strftime('%Y-%m-%d %H:%M:%S')]
        for command in commands:
            result = subprocess.run(command, text=True, stdout=subprocess.PIPE,
                                    stderr=subprocess.STDOUT, timeout=5)
            chunks.append(' '.join(command) + '\n' + result.stdout)
        result = subprocess.run(['journalctl', '-u', 'wpa_supplicant', '-u', 'NetworkManager',
                                 '--since', '2 minutes ago', '--no-pager', '-n', '150'],
                                text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=5)
        chunks.append('\n'.join(line for line in result.stdout.splitlines()
                                if re.search(r'P2P|WPS|wifi-p2p|p2p-', line)))
        destination.write_text('\n'.join(chunks))
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        print('Diagnóstico indisponível: ' + str(error), flush=True)


def call(path, method, *args):
    if shutil.which('gdbus'):
        return run('gdbus', 'call', '--system', '--dest', SERVICE,
                   '--object-path', path, '--method', method, *args)
    interface, member = method.rsplit('.', 1)
    if member == 'Get':
        values = ['ss', *args]
    elif member == 'GetAll':
        values = ['s', *args]
    elif member == 'StartFind':
        values = ['a{sv}', '1', 'timeout', 'i', '30']
    else:
        raise RuntimeError('Método D-Bus não suportado: ' + method)
    return run('busctl', '--system', 'call', SERVICE, path, interface, member, *values).replace(chr(34), chr(39))


def device_path(device):
    return run('nmcli', '-g', 'GENERAL.DBUS-PATH', 'device', 'show', device)


def peers(device):
    path = device_path(device)
    call(path, SERVICE + '.Device.WifiP2P.StartFind', "{'timeout': <30>}")
    print('Buscando vizinhos Wi-Fi Direct…', flush=True)
    time.sleep(5)
    result = call(path, 'org.freedesktop.DBus.Properties.Get', SERVICE + '.Device.WifiP2P', 'Peers')
    for peer in re.findall(r"'(/org/freedesktop/NetworkManager/WifiP2PPeer/\d+)'", result):
        print(call(peer, 'org.freedesktop.DBus.Properties.GetAll', SERVICE + '.WifiP2PPeer'))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['scan', 'connect', 'remove'])
    parser.add_argument('--device', default='p2p-dev-wlan0')
    parser.add_argument('--join-existing', action='store_true', help='Usar entrada explícita via wpa_cli em grupo já criado; requer autenticação administrativa')
    parser.add_argument('--peer', help='MAC do vizinho exibido por scan')
    args = parser.parse_args()
    if args.action == 'scan':
        peers(args.device)
        return
    if not args.peer or not re.fullmatch(r'(?:[0-9a-fA-F]{2}:){5}[0-9a-fA-F]{2}', args.peer):
        parser.error('--peer deve ser o MAC do vizinho confirmado')
    name = 'master-p2p-' + args.peer.replace(':', '').lower()
    existing = run('nmcli', '-g', 'NAME', 'connection', 'show').splitlines()
    if args.action == 'remove':
        if name in existing:
            subprocess.run(['nmcli', 'connection', 'down', name], check=False)
            run('nmcli', 'connection', 'delete', name)
        return
    if name not in existing:
        # NM P2P device names may exceed the kernel interface-name limit.
        # Select that device at activation, not in connection.interface-name.
        run('nmcli', 'connection', 'add', 'type', 'wifi-p2p', 'con-name', name,
            'ifname', '*', 'wifi-p2p.peer', args.peer, 'wifi-p2p.wps-method', 'pbc',
            'connection.autoconnect', 'no', 'ipv4.method', 'auto', 'ipv4.never-default', 'yes',
            'ipv4.ignore-auto-dns', 'yes', 'ipv6.method', 'disabled')
    print('Confirme o pareamento no outro dispositivo, se solicitado.', flush=True)
    if args.join_existing:
        process = subprocess.Popen(['nmcli', '--wait', '50', 'connection', 'up', name, 'ifname', args.device])
        try:
            time.sleep(2)
            if process.poll() is None:
                helper = shutil.which('wpa_cli') or '/usr/sbin/wpa_cli'
                prefix = [] if os.geteuid() == 0 else ['pkexec']
                directory, control = control_socket(args.device)
                print('Controle Wi-Fi Direct: ' + directory + '/' + control, flush=True)
                result = run(*prefix, helper, '-p', directory, '-i', control,
                             'p2p_connect', args.peer, 'pbc', 'join')
                if result != 'OK':
                    raise RuntimeError('Entrada P2P recusada: ' + result)
            code = process.wait(timeout=55)
            if code:
                raise RuntimeError('NetworkManager não concluiu a conexão')
        except BaseException:
            diagnostics(args.device, args.peer)
            if process.poll() is None:
                process.terminate()
                process.wait()
            subprocess.run(['nmcli', 'connection', 'down', name], check=False)
            raise
    else:
        subprocess.run(['nmcli', '--wait', '50', 'connection', 'up', name, 'ifname', args.device], check=True)
    result = call(device_path(args.device), 'org.freedesktop.DBus.Properties.Get', SERVICE + '.Device', 'IpInterface')
    print('Interface física do enlace:', result)
    print('Use essa interface como último argumento de: master-overlay lan IPV6 TUN KEYFILE INTERFACE_FISICA')


if __name__ == '__main__':
    main()
