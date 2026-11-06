package com.marco.mastermesh;

import android.content.Context;
import android.net.wifi.p2p.*;
import android.os.*;

/** Owns only the temporary P2P group created for this VPN session. */
final class WifiDirectGroup implements AutoCloseable {
    static volatile WifiDirectGroup active;
    volatile String[] peerLabels=new String[0],peerAddresses=new String[0];
    volatile String pairing="";
    private final WifiP2pManager manager;
    private final WifiP2pManager.Channel channel;
    private final Handler handler=new Handler(Looper.getMainLooper());
    private volatile boolean closed;
    private boolean created;
    private final android.content.SharedPreferences preferences;
    private final java.util.Set<String> trusted;
    private long nextDiscovery, nextPairing, nextGroup;
    private boolean creating;
    volatile String interfaceName;
    volatile String status="Criando enlace Wi-Fi Direct";
    WifiDirectGroup(Context context){
        preferences=context.getSharedPreferences("master-p2p",Context.MODE_PRIVATE);
        trusted=new java.util.HashSet<>(preferences.getStringSet("trusted",java.util.Collections.emptySet()));
        manager=context.getSystemService(WifiP2pManager.class);
        if(manager==null)throw new IllegalStateException("Wi-Fi Direct indisponível");
        channel=manager.initialize(context,Looper.getMainLooper(),()->{interfaceName=null;status="Canal Wi-Fi Direct encerrado";});
        active=this;
        handler.post(this::refresh);
    }
    private void create(){
        long now=SystemClock.elapsedRealtime();if(closed||creating||now<nextGroup)return;
        creating=true;nextGroup=now+15000;
        manager.createGroup(channel,new WifiP2pManager.ActionListener(){
            public void onSuccess(){creating=false;created=true;if(closed)remove();}
            public void onFailure(int reason){creating=false;status="Aguardando Wi-Fi Direct: "+reason;}
        });
    }
    void discover(){handler.post(()->manager.discoverPeers(channel,new WifiP2pManager.ActionListener(){
        public void onSuccess(){pairing="Buscando vizinhos";}
        public void onFailure(int reason){pairing="Busca: "+reason;}
    }));}
    void connect(int index){
        String[] addresses=peerAddresses;if(index<0||index>=addresses.length)return;
        trusted.add(addresses[index]);preferences.edit().putStringSet("trusted",new java.util.HashSet<>(trusted)).apply();
        pair(addresses[index]);
    }
    private void pair(String address){
        if(closed)return;
        nextPairing=SystemClock.elapsedRealtime()+30000;
        WifiP2pConfig config=new WifiP2pConfig();config.deviceAddress=address;config.wps.setup=android.net.wifi.WpsInfo.PBC;
        handler.post(()->manager.connect(channel,config,new WifiP2pManager.ActionListener(){
            public void onSuccess(){pairing="Pareamento solicitado";}
            public void onFailure(int reason){pairing="Pareamento: "+reason;}
        }));
    }
    private void refresh(){
        if(closed)return;
        manager.requestPeers(channel,list->{
            java.util.List<String> labels=new java.util.ArrayList<>(),addresses=new java.util.ArrayList<>();
            for(WifiP2pDevice peer:list.getDeviceList()){labels.add(peer.deviceName+" · "+peer.deviceAddress);addresses.add(peer.deviceAddress);}
            peerAddresses=addresses.toArray(new String[0]);peerLabels=labels.toArray(new String[0]);
        });
        manager.requestGroupInfo(channel,group->{
            if(closed)return;
            interfaceName=group==null?null:group.getInterface();
            if(group==null){create();}
            else {
                boolean changed=false;
                for(WifiP2pDevice client:group.getClientList())changed|=trusted.add(client.deviceAddress);
                if(changed)preferences.edit().putStringSet("trusted",new java.util.HashSet<>(trusted)).apply();
                long now=SystemClock.elapsedRealtime();
                if(group.getClientList().isEmpty()){
                    if(now>=nextDiscovery){nextDiscovery=now+15000;discover();}
                    if(now>=nextPairing)for(String address:peerAddresses)if(trusted.contains(address)){pair(address);break;}
                }
            }
            status=group==null?"Aguardando grupo Wi-Fi Direct":"Wi-Fi Direct · "+group.getNetworkName()+" · "+group.getClientList().size()+" cliente(s)";
            handler.postDelayed(this::refresh,2000);
        });
    }
    private void remove(){manager.removeGroup(channel,new WifiP2pManager.ActionListener(){public void onSuccess(){channel.close();}public void onFailure(int reason){channel.close();}});}
    public void close(){if(active==this)active=null;closed=true;interfaceName=null;handler.removeCallbacksAndMessages(null);handler.post(()->{if(created)remove();else channel.close();});}
}
