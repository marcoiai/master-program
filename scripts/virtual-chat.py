#!/usr/bin/env python3
"""Visible IPv6 chat demo. HTTP UI is loopback-only; messages use the overlay UDP socket."""
import argparse
import ipaddress
import json
import socket
import threading
import uuid
from collections import OrderedDict
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PREFIX = ipaddress.ip_network('fd7a:115c:a1e0::/64')
PORT = 17323
PAGE = '''<!doctype html><html lang="pt-BR"><meta charset="utf-8"><title>Conversa · Rede virtual</title>
<style>body{font:18px system-ui;max-width:760px;margin:35px auto;padding:20px;background:#111827;color:#eee}input,button{font:inherit;padding:12px;border-radius:8px;border:1px solid #475569}input{background:#1e293b;color:white}button{background:#34d399;cursor:pointer}#messages{height:48vh;overflow:auto;white-space:pre-wrap;background:#1e293b;padding:20px;border-radius:12px;margin:20px 0}form{display:flex;gap:10px}#text{flex:1;min-width:0}#peer{width:90%}small{color:#a5b4fc}</style>
<h1>Conversa pela rede virtual</h1><p id="own"></p><small>Mensagens IPv6 entre Linux e Droid · Pi como relay</small>
<p><label>Destinatário<br><input id="peer" value="fd7a:115c:a1e0::2"></label></p><div id="messages" aria-live="polite"></div>
<form id="form"><input id="text" placeholder="Escreva uma mensagem" autocomplete="off" required><button>Enviar</button></form><p id="error"></p>
<script>let previous='';async function refresh(){try{const r=await fetch('/state');const s=await r.json();document.querySelector('#own').textContent='Seu IPv6: '+s.own;const text=s.messages.join('\\n\\n');if(text!==previous){previous=text;const box=document.querySelector('#messages');box.textContent=text;box.scrollTop=box.scrollHeight;}}catch(e){} }setInterval(refresh,500);refresh();document.querySelector('#form').onsubmit=async e=>{e.preventDefault();const input=document.querySelector('#text');const r=await fetch('/send',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({peer:document.querySelector('#peer').value,text:input.value})});const s=await r.json();document.querySelector('#error').textContent=s.error||'';if(r.ok)input.value='';refresh();};</script></html>'''


def address(value):
    ip = ipaddress.IPv6Address(value)
    if ip not in PREFIX or ip == PREFIX.network_address:
        raise ValueError('Use um IPv6 da rede virtual')
    return str(ip)


class Chat:
    def __init__(self, own):
        self.own = address(own)
        self.lock = threading.RLock()
        self.history, self.pending, self.seen = OrderedDict(), OrderedDict(), OrderedDict()
        self.socket = socket.socket(socket.AF_INET6, socket.SOCK_DGRAM)
        self.socket.bind((self.own, PORT))
        threading.Thread(target=self.receive, daemon=True).start()

    @staticmethod
    def bounded(mapping, limit):
        while len(mapping) > limit:
            mapping.popitem(last=False)

    def transmit(self, message, peer):
        raw = json.dumps(message, ensure_ascii=False).encode()
        if len(raw) > 1200:
            raise ValueError('Mensagem excede o tamanho do pacote')
        self.socket.sendto(raw, (peer, PORT))

    def send(self, peer, text):
        peer = address(peer)
        if not isinstance(text, str) or not text.strip() or len(text.encode()) > 800:
            raise ValueError('Use uma mensagem de até 800 bytes')
        ident = str(uuid.uuid4())
        with self.lock:
            self.pending[ident] = peer
            self.history[ident] = f'Você → {peer} · aguardando confirmação\n{text}'
            self.bounded(self.history, 100)
            self.bounded(self.pending, 100)
            try:
                self.transmit(dict(v=1, type='message', id=ident, text=text), peer)
            except Exception:
                self.pending.pop(ident, None)
                self.history[ident] = f'Falha ao enviar → {peer}\n{text}'
                raise
        return ident

    def receive(self):
        while True:
            raw, remote = self.socket.recvfrom(1201)
            try:
                peer = address(remote[0])
                if len(raw) > 1200 or remote[1] != PORT:
                    continue
                message = json.loads(raw)
                ident = message['id']
                if message['v'] != 1 or not isinstance(ident, str) or not 0 < len(ident) <= 64:
                    continue
                with self.lock:
                    if message['type'] == 'message':
                        text = message['text']
                        if not isinstance(text, str) or len(text.encode()) > 800:
                            continue
                        token = (peer, ident)
                        if token not in self.seen:
                            self.seen[token] = True
                            self.history[token] = f'{peer} → Você\n{text}'
                            self.bounded(self.seen, 256)
                            self.bounded(self.history, 100)
                            print(f'Recebido de {peer}: {text}', flush=True)
                        self.transmit(dict(v=1, type='ack', id=ident), peer)
                    elif message['type'] == 'ack' and self.pending.get(ident) == peer:
                        self.pending.pop(ident)
                        if ident in self.history:
                            self.history[ident] = self.history[ident].replace('aguardando confirmação', 'recebido no destino', 1)
                            print(f'Confirmado por {peer}: {ident}', flush=True)
            except (ValueError, KeyError, TypeError, OSError):
                continue


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--address', default='fd7a:115c:a1e0::1')
    parser.add_argument('--port', type=int, default=17324)
    args = parser.parse_args()
    chat = Chat(args.address)
    origin = f'http://127.0.0.1:{args.port}'

    class Handler(BaseHTTPRequestHandler):
        def respond(self, code, data, kind='application/json'):
            raw = data.encode() if isinstance(data, str) else json.dumps(data).encode()
            self.send_response(code)
            self.send_header('Content-Type', kind + '; charset=utf-8')
            self.send_header('Content-Length', str(len(raw)))
            self.send_header('Cache-Control', 'no-store')
            self.end_headers()
            self.wfile.write(raw)

        def do_GET(self):
            if self.path == '/':
                self.respond(200, PAGE, 'text/html')
            elif self.path == '/state':
                with chat.lock:
                    self.respond(200, dict(own=chat.own, messages=list(chat.history.values())))
            else:
                self.respond(404, {})

        def do_POST(self):
            if self.path != '/send':
                return self.respond(404, {})
            if self.headers.get('Origin', origin) != origin or self.headers.get('Host') != f'127.0.0.1:{args.port}':
                return self.respond(403, dict(error='Origem inválida'))
            try:
                length = int(self.headers.get('Content-Length', '0'))
                if not 0 < length <= 4096:
                    raise ValueError('Tamanho inválido')
                data = json.loads(self.rfile.read(length))
                ident = chat.send(data['peer'], data['text'])
                self.respond(200, dict(id=ident))
            except (ValueError, KeyError, TypeError, OSError) as error:
                self.respond(400, dict(error=str(error)))

        def log_message(self, *_):
            pass

    print(f'Abra {origin} · IPv6 {chat.own}', flush=True)
    ThreadingHTTPServer(('127.0.0.1', args.port), Handler).serve_forever()


if __name__ == '__main__':
    main()
