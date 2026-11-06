package com.marco.mastermesh;

import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import org.json.JSONObject;

/** Small, bounded demo protocol carried by ordinary IPv6 UDP sockets inside the VPN. */
public final class VirtualChat implements AutoCloseable {
    public static final int PORT = 17323;
    private static final LinkedHashMap<String,String> history = new LinkedHashMap<>();
    private static final LinkedHashMap<String,String> pending = new LinkedHashMap<>();
    private static final Set<String> seen = new LinkedHashSet<>();
    public static volatile VirtualChat active;
    private final DatagramSocket socket;
    private volatile boolean running = true;
    public VirtualChat(byte[] own) throws Exception {
        socket = new DatagramSocket(new InetSocketAddress(InetAddress.getByAddress(own), PORT));
        socket.setSoTimeout(1000);
        active = this;
        new Thread(this::receive, "virtual-chat").start();
    }
    private static synchronized void line(String id, String text) {
        history.put(id,text);
        while(history.size()>100)history.remove(history.keySet().iterator().next());
    }
    public static synchronized String transcript() { return String.join("\n\n",history.values()); }
    public static void send(String destination,String text) {
        VirtualChat chat=active;
        new Thread(()->{
            String id=UUID.randomUUID().toString();
            try {
                if(chat==null)throw new Exception("Conecte a rede virtual primeiro");
                byte[] target=OverlayCodec.address(destination);
                if(text.trim().isEmpty()||text.getBytes(StandardCharsets.UTF_8).length>800)
                    throw new Exception("Use uma mensagem de até 800 bytes");
                JSONObject message=new JSONObject().put("v",1).put("type","message").put("id",id).put("text",text);
                synchronized(VirtualChat.class){
                    pending.put(id,destination);
                    while(pending.size()>100)pending.remove(pending.keySet().iterator().next());
                    line(id,"Você → "+destination+" · aguardando confirmação\n"+text);
                }
                chat.transmit(message,InetAddress.getByAddress(target),PORT);
            }catch(Exception error){line(id,"Falha ao enviar: "+error.getMessage());}
        },"virtual-chat-send").start();
    }
    private void transmit(JSONObject message,InetAddress target,int port)throws Exception {
        byte[] bytes=message.toString().getBytes(StandardCharsets.UTF_8);
        if(bytes.length>1200)throw new Exception("Mensagem excede o tamanho do pacote");
        socket.send(new DatagramPacket(bytes,bytes.length,target,port));
    }
    private void receive(){
        while(running){
            try {
                byte[] bytes=new byte[1201];DatagramPacket packet=new DatagramPacket(bytes,bytes.length);socket.receive(packet);
                if(packet.getLength()>1200||packet.getPort()!=PORT)continue;
                String peer=packet.getAddress().getHostAddress();OverlayCodec.address(peer);
                JSONObject message=new JSONObject(new String(bytes,0,packet.getLength(),StandardCharsets.UTF_8));
                String id=message.getString("id"),type=message.getString("type");
                if(message.getInt("v")!=1||id.length()>64||id.isEmpty())continue;
                if(type.equals("message")){
                    String body=message.getString("text");
                    if(body.getBytes(StandardCharsets.UTF_8).length>800)continue;
                    synchronized(VirtualChat.class){
                        String token=peer+"/"+id;
                        if(seen.add(token))line(token,peer+" → Você\n"+body);
                        while(seen.size()>256)seen.remove(seen.iterator().next());
                    }
                    transmit(new JSONObject().put("v",1).put("type","ack").put("id",id),packet.getAddress(),PORT);
                }else if(type.equals("ack")){
                    synchronized(VirtualChat.class){
                        String target=pending.get(id);
                        if(target!=null&&InetAddress.getByName(target).equals(packet.getAddress())){
                            pending.remove(id);String old=history.get(id);
                            if(old!=null)line(id,old.replace("aguardando confirmação","recebido no destino"));
                        }
                    }
                }
            }catch(SocketTimeoutException ignored){}catch(Exception error){if(!running)break;}
        }
    }
    public void close(){running=false;socket.close();if(active==this)active=null;}
}
