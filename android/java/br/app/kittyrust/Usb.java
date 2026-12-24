package br.app.kittyrust;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbManager;
import com.hoho.android.usbserial.driver.UsbSerialDriver;
import com.hoho.android.usbserial.driver.UsbSerialPort;
import com.hoho.android.usbserial.driver.UsbSerialProber;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Porta serial por adaptador USB (FTDI, CP210x, CH34x, PL2303, CDC). */
final class Usb {
    private final UsbSerialPort port;

    private Usb(UsbSerialPort p) { port = p; }

    /** O nome segue o adaptador, e não a entrada USB, para a sessão salva continuar valendo. */
    private static String name(UsbSerialPort p) {
        UsbDevice d = p.getDevice();
        String kind = p.getDriver().getClass().getSimpleName().replace("SerialDriver", "");
        String s = String.format("%s %04x:%04x", kind, d.getVendorId(), d.getProductId());
        return p.getPortNumber() > 0 ? s + " #" + (p.getPortNumber() + 1) : s;
    }

    private static List<UsbSerialPort> all(Context c) {
        List<UsbSerialPort> out = new ArrayList<>();
        UsbManager m = c.getSystemService(UsbManager.class);
        if (m == null) return out;
        for (UsbSerialDriver d : UsbSerialProber.getDefaultProber().findAllDrivers(m)) out.addAll(d.getPorts());
        return out;
    }

    static String[] ports(Context c) {
        return all(c).stream().map(Usb::name).toArray(String[]::new);
    }

    /** Pode esperar a pessoa autorizar o adaptador: chame fora da linha da interface. */
    static Usb open(Context c, String name, int baud, int bits, int stop, int parity, int flow) throws Exception {
        UsbSerialPort p = all(c).stream().filter(x -> name(x).equals(name)).findFirst()
            .orElseThrow(() -> new IOException("adaptador USB não encontrado / USB adapter not found"));
        UsbManager m = c.getSystemService(UsbManager.class);
        UsbDevice d = p.getDevice();
        if (!m.hasPermission(d)) ask(c, m, d);
        UsbDeviceConnection link = m.hasPermission(d) ? m.openDevice(d) : null;
        if (link == null) throw new IOException("acesso ao adaptador negado / adapter access denied");
        try {
            p.open(link);
            p.setParameters(baud, bits, stop, parity);
            if (flow != 0) p.setFlowControl(flow == 'R' ? UsbSerialPort.FlowControl.RTS_CTS : UsbSerialPort.FlowControl.XON_XOFF);
            try {
                p.setDTR(true);
                if (flow != 'R') p.setRTS(true);
            } catch (UnsupportedOperationException ignored) { }
        } catch (Exception e) {
            try { p.close(); } catch (Exception ignored) { }
            if (e instanceof UnsupportedOperationException) throw new IOException("opção não aceita por este adaptador / option not supported by this adapter");
            throw e;
        }
        return new Usb(p);
    }

    private static void ask(Context c, UsbManager m, UsbDevice d) throws InterruptedException {
        String action = c.getPackageName() + ".USB";
        CountDownLatch done = new CountDownLatch(1);
        BroadcastReceiver r = new BroadcastReceiver() {
            @Override
            public void onReceive(Context x, Intent i) { done.countDown(); }
        };
        c.registerReceiver(r, new IntentFilter(action), Context.RECEIVER_NOT_EXPORTED);
        try {
            Intent i = new Intent(action).setPackage(c.getPackageName());
            m.requestPermission(d, PendingIntent.getBroadcast(c, 0, i, PendingIntent.FLAG_MUTABLE));
            done.await(60, TimeUnit.SECONDS);
        } finally {
            c.unregisterReceiver(r);
        }
    }

    /** Espera por dados; termina com erro quando a porta é fechada. */
    int read(byte[] buf) throws IOException { return port.read(buf, 0); }

    void write(byte[] data) throws IOException { port.write(data, 2000); }

    void close() {
        try { port.close(); } catch (Exception ignored) { }
    }
}
