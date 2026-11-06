package com.marco.mastermesh;

import android.net.*;
import android.net.wifi.WifiManager;
import android.os.SystemClock;
import java.io.*;
import java.net.*;
import java.util.*;

/** Peer-to-peer UDP on a shared Wi-Fi LAN. No fixed peer, relay or Internet needed. */
final class LanCarrier implements AutoCloseable {
    private static final int PORT=8789;
    private final MulticastSocket socket;
    private final WifiManager.MulticastLock lock;
    private final InetAddress group;
    private final OverlayCodec codec;
    private final byte[] own;
    private final OutputStream tunnel;
    private final Map<String,Peer> peers=new LinkedHashMap<>();
    private long nextHello;
    private final long opened=SystemClock.elapsedRealtime();
    volatile long received;
    private static final class Peer {
        byte[] ip; InetSocketAddress endpoint; long at;
        Peer(byte[] ip,InetSocketAddress endpoint,long at){this.ip=ip;this.endpoint=endpoint;this.at=at;}
    }
    LanCarrier(MeshVpnService service,OverlayCodec codec,byte[] own,OutputStream tunnel,String physicalInterface)throws Exception {
        this.codec=codec;this.own=own;this.tunnel=tunnel;
        ConnectivityManager manager=service.getSystemService(ConnectivityManager.class);
        NetworkInterface iface=physicalInterface==null?null:NetworkInterface.getByName(physicalInterface);
        if(physicalInterface==null)for(Network network:manager.getAllNetworks()){
            NetworkCapabilities caps=manager.getNetworkCapabilities(network);
            LinkProperties props=manager.getLinkProperties(network);
            if(caps!=null&&caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)&&props!=null&&props.getInterfaceName()!=null){
                iface=NetworkInterface.getByName(props.getInterfaceName());break;
            }
        }
        if(iface==null)throw new IOException("Aguardando interface Wi-Fi do enlace");
        group=InetAddress.getByName("239.255.77.86");
        lock=service.getApplicationContext().getSystemService(WifiManager.class).createMulticastLock("master-direct-lan");
        lock.setReferenceCounted(false);
        socket=new MulticastSocket(null);
        try{
            socket.setReuseAddress(false);socket.bind(new InetSocketAddress("0.0.0.0",PORT));
            if(!service.protect(socket))throw new IOException("Transporte não protegido");
            socket.setNetworkInterface(iface);socket.setTimeToLive(1);socket.setLoopbackMode(true);socket.setSoTimeout(500);
            lock.acquire();socket.joinGroup(new InetSocketAddress(group,PORT),iface);
        }catch(Exception error){close();throw error;}
    }
    synchronized int peerCount(){return peers.size();}
    private synchronized void expire(long now){peers.values().removeIf(p->now-p.at>=15000);}
    private void transmit(byte[] wire,SocketAddress destination)throws IOException {socket.send(new DatagramPacket(wire,wire.length,destination));}
    private synchronized List<InetSocketAddress> targets(byte[] destination){
        List<InetSocketAddress> result=new ArrayList<>();
        for(Peer p:peers.values())if(Arrays.equals(destination,OverlayCodec.GROUP)||Arrays.equals(destination,p.ip))result.add(p.endpoint);
        return result;
    }
    boolean send(byte[] packet,byte[] destination)throws Exception{
        expire(SystemClock.elapsedRealtime());byte[] wire=codec.encode(1,own,destination,packet);
        List<InetSocketAddress> destinations=targets(destination);
        for(InetSocketAddress target:destinations)transmit(wire,target);
        return !destinations.isEmpty();
    }
    void poll()throws Exception{
        long now=SystemClock.elapsedRealtime();expire(now);
        if(now-opened>20000&&peerCount()==0)throw new IOException("Buscando vizinhos no Wi-Fi");
        if(now>=nextHello){
            byte[] hello=codec.encode(0,own,new byte[16],new byte[0]);
            transmit(hello,new InetSocketAddress(group,PORT));
            for(InetSocketAddress peer:targets(OverlayCodec.GROUP))transmit(hello,peer);
            nextHello=now+2000;
        }
        byte[] bytes=new byte[2048];DatagramPacket packet=new DatagramPacket(bytes,bytes.length);
        try{socket.receive(packet);}catch(SocketTimeoutException ignored){return;}
        if(packet.getPort()!=PORT)return;
        OverlayCodec.Frame frame;
        try{frame=codec.frame(Arrays.copyOf(bytes,packet.getLength()));}catch(Exception malformed){return;}
        if(frame==null||Arrays.equals(frame.source,own))return;
        String id=Arrays.toString(frame.source);InetSocketAddress remote=(InetSocketAddress)packet.getSocketAddress();
        synchronized(this){
            if(frame.kind==0){
                if(peers.size()<32||peers.containsKey(id))peers.put(id,new Peer(frame.source,remote,now));
                return;
            }
            Peer peer=peers.get(id);
            if(frame.kind!=1||peer==null||!peer.endpoint.equals(remote))return;
        }
        if(Arrays.equals(frame.destination,own)||Arrays.equals(frame.destination,OverlayCodec.GROUP)){
            tunnel.write(frame.packet);received++;
        }
    }
    public void close(){socket.close();if(lock.isHeld())lock.release();}
}
