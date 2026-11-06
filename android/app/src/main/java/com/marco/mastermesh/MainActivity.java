package com.marco.mastermesh;

import android.app.Activity;
import android.os.Bundle;
import android.os.Handler;
import android.content.Intent;
import android.net.VpnService;
import android.text.InputType;
import android.widget.*;
import java.io.*;
import java.util.Properties;

public class MainActivity extends Activity {
    private EditText relay, address, key, internetMaster;
    private CheckBox direct, p2p, mesh;
    private Spinner p2pPeers;
    private String peersSignature="";
    private TextView status, messages;
    private ScrollView conversation;
    private String lastTranscript="";
    private final Handler handler = new Handler();
    private final Runnable update = new Runnable() {
        public void run() { status.setText(MeshVpnService.status);
            WifiDirectGroup group=WifiDirectGroup.active;
            String[] labels=group==null?new String[0]:group.peerLabels;
            String signature=java.util.Arrays.toString(labels);
            if(!signature.equals(peersSignature)){peersSignature=signature;p2pPeers.setAdapter(new ArrayAdapter<String>(MainActivity.this,android.R.layout.simple_spinner_dropdown_item,labels));}
            String transcript=VirtualChat.transcript();
            if(!transcript.equals(lastTranscript)){
                lastTranscript=transcript;messages.setText(transcript);
                conversation.post(()->conversation.fullScroll(ScrollView.FOCUS_DOWN));
            }
            handler.postDelayed(this, 500); }
    };
    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        LinearLayout layout = new LinearLayout(this); layout.setOrientation(LinearLayout.VERTICAL); layout.setPadding(30,55,30,24);
        TextView title=new TextView(this); title.setText("Master Program · Rede virtual\nProtótipo IPv6"); title.setTextSize(23); layout.addView(title);
        TextView explanation=new TextView(this); explanation.setText("Somente fd7a:115c:a1e0::/64 usa o túnel. A internet normal mantém sua rota.\n"); layout.addView(explanation);
        relay=field(layout,"Relay (IP:porta)");address=field(layout,"IPv6 virtual");key=field(layout,"Chave da rede (64 hex)");
        key.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD);
        Properties config=readConfig(); relay.setText(config.getProperty("relay","")); address.setText(config.getProperty("address","fd7a:115c:a1e0::2"));key.setText(config.getProperty("key",""));
        internetMaster=field(layout,"Master pela internet (IP:porta, opcional)");internetMaster.setText(config.getProperty("internetMaster",""));
        mesh=new CheckBox(this);mesh.setText("Mesh · Bluetooth + internet (via Meshat)");mesh.setChecked("mesh".equals(config.getProperty("mode")));layout.addView(mesh);
        direct=new CheckBox(this);direct.setText("Wi-Fi local · sem relay");direct.setChecked("lan".equals(config.getProperty("mode"))||"p2p".equals(config.getProperty("mode")));layout.addView(direct);
        p2p=new CheckBox(this);p2p.setText("Criar enlace Wi-Fi Direct · sem roteador");p2p.setChecked("p2p".equals(config.getProperty("mode")));layout.addView(p2p);
        relay.setEnabled(!direct.isChecked()&&!mesh.isChecked());
        mesh.setOnCheckedChangeListener((button,checked)->{if(checked){direct.setChecked(false);p2p.setChecked(false);}relay.setEnabled(!checked&&!direct.isChecked());});
        direct.setOnCheckedChangeListener((button,checked)->{if(checked)mesh.setChecked(false);relay.setEnabled(!checked&&!mesh.isChecked());if(!checked)p2p.setChecked(false);});
        p2p.setOnCheckedChangeListener((button,checked)->{if(checked)direct.setChecked(true);});
        Button start=new Button(this);start.setText("Conectar rede virtual");layout.addView(start);
        start.setOnClickListener(v->{
            try {
                String ip=address.getText().toString().trim();OverlayCodec.address(ip);OverlayCodec.key(key.getText().toString().trim());if(!direct.isChecked()&&!mesh.isChecked())MeshVpnService.endpoint(relay.getText().toString().trim());
                String internet=internetMaster.getText().toString().trim();if(!internet.isEmpty())MeshVpnService.endpoint(internet);
                Properties p=new Properties();p.setProperty("internetMaster",internet);p.setProperty("mode",mesh.isChecked()?"mesh":p2p.isChecked()?"p2p":direct.isChecked()?"lan":"relay");p.setProperty("relay",relay.getText().toString().trim());p.setProperty("address",ip);p.setProperty("key",key.getText().toString().trim());
                try(FileOutputStream out=openFileOutput("overlay.properties",MODE_PRIVATE)){p.store(out,"Private virtual-network settings");}
                prepareVpn();
            } catch(Exception e){status.setText("Configuração inválida: "+e.getMessage());}
        });
        Button stop=new Button(this);stop.setText("Desconectar");layout.addView(stop);stop.setOnClickListener(v->stopService(new Intent(this,MeshVpnService.class)));
        status=new TextView(this);layout.addView(status);
        Button discover=new Button(this);discover.setText("Buscar vizinhos Wi-Fi Direct");layout.addView(discover);
        discover.setOnClickListener(v->{WifiDirectGroup group=WifiDirectGroup.active;if(group!=null)group.discover();});
        p2pPeers=new Spinner(this);layout.addView(p2pPeers);
        Button pair=new Button(this);pair.setText("Conectar vizinho selecionado");layout.addView(pair);
        pair.setOnClickListener(v->{WifiDirectGroup group=WifiDirectGroup.active;if(group!=null)group.connect(p2pPeers.getSelectedItemPosition());});
        TextView chatTitle=new TextView(this);chatTitle.setText("Conversa pela rede virtual");chatTitle.setTextSize(20);layout.addView(chatTitle);
        EditText destination=field(layout,"IPv6 do destinatário");destination.setText("fd7a:115c:a1e0::1");
        conversation=new ScrollView(this);messages=new TextView(this);messages.setTextIsSelectable(true);conversation.addView(messages);
        layout.addView(conversation,new LinearLayout.LayoutParams(-1,(int)(180*getResources().getDisplayMetrics().density)));
        EditText message=field(layout,"Escreva uma mensagem");
        Button send=new Button(this);send.setText("Enviar mensagem");layout.addView(send);
        send.setOnClickListener(v->{VirtualChat.send(destination.getText().toString().trim(),message.getText().toString());message.setText("");});
        ScrollView scroll=new ScrollView(this);scroll.addView(layout);setContentView(scroll);
    }
    private EditText field(LinearLayout layout,String hint){EditText view=new EditText(this);view.setHint(hint);view.setSingleLine(true);layout.addView(view);return view;}
    private Properties readConfig(){Properties p=new Properties();try(FileInputStream in=openFileInput("overlay.properties")){p.load(in);}catch(IOException ignored){}return p;}
    private void prepareVpn(){
        if(p2p.isChecked()){
            String permission=android.os.Build.VERSION.SDK_INT>=33?"android.permission.NEARBY_WIFI_DEVICES":"android.permission.ACCESS_FINE_LOCATION";
            if(checkSelfPermission(permission)!=android.content.pm.PackageManager.PERMISSION_GRANTED){requestPermissions(new String[]{permission},2);return;}
        }
        Intent prepare=VpnService.prepare(this);if(prepare!=null)startActivityForResult(prepare,1);else startVpn();
    }
    @Override public void onRequestPermissionsResult(int request,String[] permissions,int[] results){
        super.onRequestPermissionsResult(request,permissions,results);
        if(request==2&&results.length>0&&results[0]==android.content.pm.PackageManager.PERMISSION_GRANTED)prepareVpn();
        else if(request==2)status.setText("Permita dispositivos Wi-Fi próximos para criar o enlace");
    }
    private void startVpn(){startForegroundService(new Intent(this,MeshVpnService.class));}
    @Override protected void onActivityResult(int request,int result,Intent data){super.onActivityResult(request,result,data);if(request==1&&result==RESULT_OK)startVpn();}
    @Override protected void onResume(){super.onResume();handler.post(update);}
    @Override protected void onPause(){handler.removeCallbacks(update);super.onPause();}
}
