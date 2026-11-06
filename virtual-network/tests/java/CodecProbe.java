package com.marco.mastermesh;
import java.net.*;
import java.nio.file.*;
import java.util.*;
public class CodecProbe {
    public static void main(String[] args)throws Exception {
        OverlayCodec codec=new OverlayCodec(OverlayCodec.key(Files.readString(Path.of(args[2])).trim()));
        byte[] own=OverlayCodec.address("fd7a:115c:a1e0::3");
        try(DatagramSocket socket=new DatagramSocket()){
            socket.connect(InetAddress.getByName(args[0]),Integer.parseInt(args[1]));socket.setSoTimeout(4000);
            byte[] reg=codec.encode(0,own,new byte[16],new byte[0]);socket.send(new DatagramPacket(reg,reg.length));
            byte[] buffer=new byte[2048];DatagramPacket incoming=new DatagramPacket(buffer,buffer.length);socket.receive(incoming);
            byte[] ack=codec.decode(Arrays.copyOf(buffer,incoming.getLength()),own);if(ack==null||ack.length!=0)throw new Exception("No authenticated ACK");
            byte[] packet=new byte[44];packet[0]=0x60;packet[5]=4;packet[6]=59;packet[7]=64;System.arraycopy(own,0,packet,8,16);System.arraycopy(own,0,packet,24,16);System.arraycopy(new byte[]{1,2,3,4},0,packet,40,4);
            byte[] wire=codec.encode(1,own,own,packet);socket.send(new DatagramPacket(wire,wire.length));incoming.setLength(buffer.length);socket.receive(incoming);
            if(!Arrays.equals(packet,codec.decode(Arrays.copyOf(buffer,incoming.getLength()),own)))throw new Exception("Payload mismatch");
            System.out.println("PASS Java/Rust AES-GCM registration and IPv6 packet relay");
        }
    }
}
