#!/usr/bin/env python3
"""Temporary repair for the tested Orange Pi USB radio; then start its monitor."""
import json
import os
from pathlib import Path
import subprocess


def output(*args):
    return subprocess.check_output(args, text=True)


def main():
    if os.geteuid() != 0:
        raise SystemExit('Execute com sudo.')
    for proc in Path('/proc').glob('[0-9]*/cmdline'):
        try:
            arguments = proc.read_bytes().split(b'\0')
        except (OSError, ProcessLookupError):
            continue
        if any(arg.endswith(b'wifi-direct-watch.py') for arg in arguments):
            raise SystemExit('Pare o monitor anterior com Ctrl+C antes da correção.')
    primary = Path('/sys/class/net/wlx880033777a60/phy80211').resolve(strict=True)
    stale = []
    for name in ['wlx820033777a60', 'wlx860033777a60']:
        base = Path('/sys/class/net') / name
        if not base.exists():
            continue
        info = output('/usr/sbin/iw', 'dev', name, 'info')
        state = json.loads(output('ip', '-j', 'address', 'show', 'dev', name))[0]
        if (base / 'phy80211').resolve() != primary or 'type P2P-client' not in info:
            raise SystemExit('Interface inesperada; preservada: ' + name)
        if 'UP' in state['flags'] or state.get('addr_info'):
            raise SystemExit('Interface ativa; preservada: ' + name)
        stale.append(name)
    # Match only dynamically created group interfaces of this radio.
    rule = '[Match]\nOriginalName=p2p-wlx8800-*\n\n[Link]\nNamePolicy=keep\nMACAddressPolicy=none\n'
    target = Path('/run/systemd/network/10-master-p2p.link')
    target.parent.mkdir(parents=True, exist_ok=True)
    if target.exists() and target.read_text() != rule:
        raise SystemExit('Já existe outra regra nesse caminho; preservada.')
    target.write_text(rule)
    subprocess.run(['udevadm', 'control', '--reload'], check=True)
    for name in stale:
        subprocess.run(['/usr/sbin/iw', 'dev', name, 'del'], check=True)
        print('Removida interface P2P parada: ' + name, flush=True)
    print('Regra temporária instalada; desaparece ao reiniciar o Pi.', flush=True)
    os.execv('/bin/sh', ['sh', '/home/mrrobot/master-overlay-test/start-direct.sh'])


if __name__ == '__main__':
    main()
