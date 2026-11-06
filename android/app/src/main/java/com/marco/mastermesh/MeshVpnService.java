package com.marco.mastermesh;

import android.app.*;
import android.content.Intent;
import android.net.VpnService;
import android.os.ParcelFileDescriptor;
import android.system.OsConstants;
import android.util.Log;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;

public class MeshVpnService extends VpnService {
    public static volatile String status="Desconectado";
    private volatile boolean running;
    private volatile DatagramSocket carrier;
    private ParcelFileDescriptor tunnel;
    private volatile ServerSocket echo;
    private VirtualChat chat;
    private volatile LanCarrier lan;
    private volatile MeshCarrier mesh;
    private WifiDirectGroup wifiDirect;
    private long sent,received;
    static InetSocketAddress endpoint(String value)throws Exception {
        int split=value.lastIndexOf(':');if(split<1)throw new IllegalArgumentException("Informe IP:porta");
        String host=value.substring(0,split).replace("[","").replace("]","");int port=Integer.parseInt(value.substring(split+1));
        if(port<1||port>65535)throw new IllegalArgumentException("Porta inválida");return new InetSocketAddress(InetAddress.getByName(host),port);
    }
    @Override public int onStartCommand(Intent intent,int flags,int startId){
        if(running)return START_NOT_STICKY;
        NotificationManager manager=getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel("overlay","Rede virtual",NotificationManager.IMPORTANCE_LOW));
        PendingIntent open=PendingIntent.getActivity(this,0,new Intent(this,MainActivity.class),PendingIntent.FLAG_IMMUTABLE);
        startForeground(1,new Notification.Builder(this,"overlay").setContentTitle("Master · Rede virtual")
            .setContentText("Túnel IPv6 experimental ativo").setSmallIcon(android.R.drawable.stat_sys_upload_done).setContentIntent(open).build());
        running=true;new Thread(this::runTunnel,"master-overlay").start();return START_NOT_STICKY;
    }
    private void runTunnel(){
        try {
            Properties config=new Properties();try(FileInputStream in=openFileInput("overlay.properties")){config.load(in);}
            byte[] own=OverlayCodec.address(config.getProperty("address",""));
            OverlayCodec codec=new OverlayCodec(OverlayCodec.key(config.getProperty("key","")));
            boolean p2p="p2p".equals(config.getProperty("mode"));
            boolean direct=p2p||"lan".equals(config.getProperty("mode"));
            boolean meshMode="mesh".equals(config.getProperty("mode"));
            InetSocketAddress remote=direct||meshMode?null:endpoint(config.getProperty("relay",""));
            tunnel=new Builder().setSession("Master virtual IPv6").setMtu(1280).setBlocking(true)
                .addAddress(InetAddress.getByAddress(own),64).addRoute("fd7a:115c:a1e0::",64)
                .addRoute("ff15::1732",128)
                .allowFamily(OsConstants.AF_INET).establish();
            if(tunnel==null)throw new IOException("VPN não autorizada");
            FileInputStream tunIn=new FileInputStream(tunnel.getFileDescriptor());
            FileOutputStream tunOut=new FileOutputStream(tunnel.getFileDescriptor());
            new Thread(()->readTunnel(tunIn,codec,own),"master-tun-read").start();
            new Thread(()->httpProbe(own),"master-ipv6-http").start();
            chat=new VirtualChat(own);
            if(meshMode){
                while(running){
                    try(MeshCarrier link=new MeshCarrier(this,codec,own,tunOut,config.getProperty("internetMaster", "").trim().isEmpty()?null:endpoint(config.getProperty("internetMaster")))){
                        mesh=link;
                        while(running){link.poll();status="Mesh · Bluetooth + internet: "+config.getProperty("address")+"\nParticipantes autenticados: "+link.peerCount()+"\nEnviados: "+sent+" · Recebidos: "+link.received+"\n"+link.internetStatus+"\nMeshat aberto para o enlace local; internet direta permanece no Master";}
                    }catch(Exception failure){if(running){status="Aguardando Meshat: "+failure.getMessage();Thread.sleep(2000);}}
                    finally{mesh=null;}
                }
                return;
            }
            if(direct){
                if(p2p)wifiDirect=new WifiDirectGroup(this);
                while(running){
                    if(p2p&&wifiDirect.interfaceName==null){status=wifiDirect.status;Thread.sleep(1000);continue;}
                    try(LanCarrier link=new LanCarrier(this,codec,own,tunOut,p2p?wifiDirect.interfaceName:null)){
                        lan=link;
                        while(running){link.poll();status=(p2p?wifiDirect.status+" · "+wifiDirect.pairing+"\n":"Direto por Wi-Fi: ")+config.getProperty("address")+"\nVizinhos: "+link.peerCount()+" · sem relay\nEnviados: "+sent+" · Recebidos: "+link.received;}
                    }catch(Exception error){if(running){status="Aguardando Wi-Fi: "+error.getMessage();Thread.sleep(2000);}}
                    finally{lan=null;}
                }
                return;
            }
            while(running){
                try(DatagramSocket socket=new DatagramSocket()){
                    if(!protect(socket))throw new IOException("Não foi possível proteger o transporte");
                    socket.connect(remote);socket.setSoTimeout(1000);carrier=socket;
                    long nextHello=0, lastAck=android.os.SystemClock.elapsedRealtime();byte[] buffer=new byte[2048];
                    while(running){
                        long now=android.os.SystemClock.elapsedRealtime();
                        if(now-lastAck>15000)throw new IOException("Sem confirmação do relay");
                        if(now>=nextHello){byte[] hello=codec.encode(0,own,new byte[16],new byte[0]);socket.send(new DatagramPacket(hello,hello.length));nextHello=now+5000;}
                        DatagramPacket datagram=new DatagramPacket(buffer,buffer.length);
                        try{socket.receive(datagram);}catch(SocketTimeoutException ignored){continue;}
                        byte[] packet;
                        try{packet=codec.decode(Arrays.copyOf(buffer,datagram.getLength()),own);}catch(Exception invalid){continue;}
                        if(packet==null)continue;
                        lastAck=android.os.SystemClock.elapsedRealtime();
                        if(packet.length>0){tunOut.write(packet);received++;}
                        status="Conectado: "+config.getProperty("address")+"\nEnviados: "+sent+" · Recebidos: "+received+"\nHTTP de teste: porta 17322";
                    }
                }catch(Exception failure){
                    carrier=null;if(!running)break;status="Reconectando: "+failure.getMessage();Thread.sleep(2000);
                }
            }
        }catch(Exception failure){status="Erro: "+failure.getMessage();Log.e("MasterOverlay","tunnel failed",failure);}
        finally{stopSelf();}
    }
    private void readTunnel(FileInputStream input,OverlayCodec codec,byte[] own){
        byte[] bytes=new byte[2048];
        try{
            while(running){int n=input.read(bytes);if(n<0)break;if(n<40)continue;
                byte[] packet=Arrays.copyOf(bytes,n),dst=Arrays.copyOfRange(packet,24,40);
                if(!OverlayCodec.validPacket(packet,own,dst))continue;
                MeshCarrier bridge=mesh;if(bridge!=null){try{bridge.send(packet,dst);sent++;}catch(Exception ignored){}continue;}
                LanCarrier direct=lan;if(direct!=null){try{if(direct.send(packet,dst))sent++;}catch(Exception ignored){}continue;}
                DatagramSocket socket=carrier;if(socket==null||socket.isClosed())continue;
                try{byte[] wire=codec.encode(1,own,dst,packet);socket.send(new DatagramPacket(wire,wire.length));sent++;}catch(IOException ignored){}
            }
        }catch(Exception failure){if(running){status="Erro TUN: "+failure.getMessage();stopSelf();}}
    }
    private void httpProbe(byte[] own){
        try(ServerSocket server=new ServerSocket(17322,4,InetAddress.getByAddress(own))){
            echo=server;server.setSoTimeout(1000);
            while(running){
                try(Socket client=server.accept()){
                    client.setSoTimeout(2000);
                    InputStream in=client.getInputStream();int suffix=0;boolean complete=false;
                    for(int i=0;i<4096;i++){int c=in.read();if(c<0)break;suffix=(suffix<<8)|c;if(suffix==0x0d0a0d0a){complete=true;break;}}
                    if(!complete)continue;
                    byte[] body="master_program: Droid alcançado pela rede virtual\n".getBytes(StandardCharsets.UTF_8);
                    OutputStream out=client.getOutputStream();out.write(("HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: "+body.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));out.write(body);out.flush();
                }catch(SocketTimeoutException ignored){}catch(IOException error){if(!running)break;}
            }
        }catch(IOException failure){if(running)Log.e("MasterOverlay","HTTP probe unavailable",failure);}
    }
    @Override public void onRevoke(){status="VPN revogada";stopSelf();}
    @Override public void onDestroy(){
        running=false;if(mesh!=null)mesh.close();if(wifiDirect!=null)wifiDirect.close();if(lan!=null)lan.close();if(chat!=null)chat.close();DatagramSocket socket=carrier;if(socket!=null)socket.close();
        try{if(echo!=null)echo.close();}catch(IOException ignored){}
        try{if(tunnel!=null)tunnel.close();}catch(IOException ignored){}
        status="Desconectado";stopForeground(STOP_FOREGROUND_REMOVE);super.onDestroy();
    }
}
