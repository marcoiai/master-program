package com.marco.mastermesh;

import java.io.*;
import java.net.*;
import java.util.*;
import android.net.VpnService;

/** One VPN, with a local Meshat bridge and an optional protected Master internet path. */
final class MeshCarrier implements AutoCloseable {
    private final DatagramSocket socket;
    private final OverlayCodec codec;
    private final byte[] own;
    private final OutputStream tun;
    private long nextHello, nextInternetHello, lastAck, openedAt;
    private final VpnService service;
    private final InetSocketAddress remote;
    private volatile DatagramSocket internet;
    private volatile boolean closed;
    String internetStatus="Internet direta não configurada";
    long received;
    private final Map<String,Long> peers=new HashMap<>();
    MeshCarrier(VpnService service,OverlayCodec codec,byte[] own,OutputStream tun,InetSocketAddress remote)throws Exception {
        this.service=service;this.remote=remote;
        this.codec=codec;this.own=own;this.tun=tun;
        socket=new DatagramSocket(new InetSocketAddress("127.0.0.1",8790));
        socket.connect(InetAddress.getByName("127.0.0.1"),8791);
        socket.setSoTimeout(10);
    }
    void send(byte[] packet,byte[] destination)throws Exception {
        byte[] wire=codec.encode(1,own,destination,packet);
        try{socket.send(new DatagramPacket(wire,wire.length));}catch(IOException ignored){}
        DatagramSocket external=internet;
        if(external!=null&&!external.isClosed())try{external.send(new DatagramPacket(wire,wire.length));}catch(IOException ignored){}
    }
    int peerCount(){long now=android.os.SystemClock.elapsedRealtime();peers.values().removeIf(at->now-at>6000);return peers.size();}
    void poll()throws Exception {
        long now=android.os.SystemClock.elapsedRealtime();
        pollInternet(now);
        if(now>=nextHello){
            nextHello=now+2000;
            byte[] hello=codec.encode(0,own,new byte[16],new byte[0]);
            try{socket.send(new DatagramPacket(hello,hello.length));}catch(PortUnreachableException ignored){}
        }
        byte[] bytes=new byte[1346];DatagramPacket datagram=new DatagramPacket(bytes,bytes.length);
        try{socket.receive(datagram);}catch(SocketTimeoutException ignored){return;}
        catch(PortUnreachableException ignored){Thread.sleep(50);return;}
        accept(Arrays.copyOf(bytes,datagram.getLength()),false,now);
    }
    private void accept(byte[] wire,boolean external,long now)throws Exception {
        OverlayCodec.Frame frame;
        try{frame=codec.frame(wire);}catch(Exception invalid){return;}
        if(frame==null||Arrays.equals(frame.source,own))return;
        if(frame.kind==2){
            if(external&&Arrays.equals(frame.destination,own)){
                lastAck=now;internetStatus="Master pela internet conectado: "+remote;
            }
            return;
        }
        if(frame.kind==0){String id=Arrays.toString(frame.source);if(peers.containsKey(id)||peers.size()<32)peers.put(id,now);return;}
        if(frame.kind==1&&(Arrays.equals(frame.destination,own)||Arrays.equals(frame.destination,OverlayCodec.GROUP))){tun.write(frame.packet);received++;}
    }
    private void pollInternet(long now){
        if(remote==null||closed)return;
        try{
            if(internet==null||now-Math.max(lastAck,openedAt)>8000){
                DatagramSocket previous=internet;internet=null;if(previous!=null)previous.close();
                DatagramSocket next=new DatagramSocket();
                try{
                    if(!service.protect(next))throw new IOException("Transporte internet não protegido");
                    next.connect(remote);next.setSoTimeout(10);
                    if(closed){next.close();return;}
                    internet=next;openedAt=now;nextInternetHello=0;
                    internetStatus="Conectando ao Master pela internet: "+remote;
                }catch(Exception failure){next.close();throw failure;}
            }
            DatagramSocket current=internet;if(current==null)return;
            if(now>=nextInternetHello){
                // A fresh authenticated hello registers the current IP and port.
                byte[] hello=codec.encode(0,own,new byte[16],new byte[0]);
                current.send(new DatagramPacket(hello,hello.length));nextInternetHello=now+2000;
            }
            byte[] bytes=new byte[1346];DatagramPacket packet=new DatagramPacket(bytes,bytes.length);
            try{current.receive(packet);}catch(SocketTimeoutException ignored){return;}
            accept(Arrays.copyOf(bytes,packet.getLength()),true,now);
        }catch(Exception failure){
            internetStatus="Aguardando Master pela internet: "+failure.getMessage();
            // The local bridge and TUN remain alive while the internet retries.
        }
    }
    @Override public void close(){closed=true;socket.close();DatagramSocket external=internet;if(external!=null)external.close();}
}
