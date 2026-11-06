package com.marco.mastermesh;
import java.net.*;
import java.nio.ByteBuffer;
import java.util.*;
import java.security.SecureRandom;
import javax.crypto.Cipher;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

final class OverlayCodec {
    static final byte[] PREFIX={(byte)0xfd,0x7a,0x11,0x5c,(byte)0xa1,(byte)0xe0,0,0};
    static final byte[] GROUP={(byte)0xff,0x15,0,0,0,0,0,0,0,0,0,0,0,0,0x17,0x32};
    static final byte[] MAGIC={'M','P','V','1'};
    private final SecretKeySpec key;
    private final SecureRandom random=new SecureRandom();
    private final LinkedHashSet<String> seen=new LinkedHashSet<>();
    OverlayCodec(byte[] key){this.key=new SecretKeySpec(key,"AES");}
    static byte[] key(String text){if(!text.matches("[0-9a-fA-F]{64}"))throw new IllegalArgumentException("Chave deve ter 64 dígitos hexadecimais");byte[] b=new byte[32];for(int i=0;i<32;i++)b[i]=(byte)Integer.parseInt(text.substring(i*2,i*2+2),16);return b;}
    static boolean inNetwork(byte[] ip){return ip.length==16&&Arrays.equals(Arrays.copyOf(ip,8),PREFIX);}
    static byte[] address(String text)throws Exception {if(!text.contains(":"))throw new IllegalArgumentException("IPv6 obrigatório");byte[] ip=InetAddress.getByName(text).getAddress();if(!inNetwork(ip)||Arrays.equals(Arrays.copyOfRange(ip,8,16),new byte[8]))throw new IllegalArgumentException("Use fd7a:115c:a1e0::/64");return ip;}
    byte[] encode(int kind,byte[] source,byte[] destination,byte[] packet)throws Exception {
        byte[] nonce=new byte[12];random.nextBytes(nonce);Cipher c=Cipher.getInstance("AES/GCM/NoPadding");c.init(Cipher.ENCRYPT_MODE,key,new GCMParameterSpec(128,nonce));c.updateAAD(MAGIC);
        byte[] plain=ByteBuffer.allocate(33+packet.length).put((byte)kind).put(source).put(destination).put(packet).array();byte[] encrypted=c.doFinal(plain);
        return ByteBuffer.allocate(16+encrypted.length).put(MAGIC).put(nonce).put(encrypted).array();
    }
    static final class Frame {
        int kind; byte[] source,destination,packet;
    }
    Frame frame(byte[] wire)throws Exception {
        if(wire.length<65||wire.length>1345||!Arrays.equals(Arrays.copyOf(wire,4),MAGIC))return null;
        byte[] nonce=Arrays.copyOfRange(wire,4,16);String id=Arrays.toString(nonce);if(seen.contains(id))return null;
        Cipher c=Cipher.getInstance("AES/GCM/NoPadding");c.init(Cipher.DECRYPT_MODE,key,new GCMParameterSpec(128,nonce));c.updateAAD(MAGIC);
        byte[] plain=c.doFinal(Arrays.copyOfRange(wire,16,wire.length));
        Frame f=new Frame();f.kind=plain[0];f.source=Arrays.copyOfRange(plain,1,17);f.destination=Arrays.copyOfRange(plain,17,33);f.packet=Arrays.copyOfRange(plain,33,plain.length);
        boolean hello=f.kind==0&&inNetwork(f.source)&&!Arrays.equals(Arrays.copyOfRange(f.source,8,16),new byte[8])&&Arrays.equals(f.destination,new byte[16])&&f.packet.length==0;
        boolean ack=f.kind==2&&Arrays.equals(f.source,new byte[16])&&inNetwork(f.destination)&&f.packet.length==0;
        if(!hello&&!ack&&!(f.kind==1&&validPacket(f.packet,f.source,f.destination)))return null;
        remember(id);return f;
    }
    byte[] decode(byte[] wire,byte[] own)throws Exception {
        Frame f=frame(wire);if(f==null)return null;
        if(f.kind==2&&Arrays.equals(f.destination,own))return new byte[0];
        if(f.kind==1&&(Arrays.equals(f.destination,own)||Arrays.equals(f.destination,GROUP)))return f.packet;
        return null;
    }
    private void remember(String id){seen.add(id);if(seen.size()>8192){Iterator<String> it=seen.iterator();it.next();it.remove();}}
    static boolean validPacket(byte[] packet,byte[] src,byte[] dst){return packet.length>=40&&packet.length<=1280&&(packet[0]&0xf0)==0x60&&40+((packet[4]&255)<<8)+(packet[5]&255)==packet.length&&inNetwork(src)&&(inNetwork(dst)||Arrays.equals(dst,GROUP))&&Arrays.equals(Arrays.copyOfRange(packet,8,24),src)&&Arrays.equals(Arrays.copyOfRange(packet,24,40),dst);}
}
