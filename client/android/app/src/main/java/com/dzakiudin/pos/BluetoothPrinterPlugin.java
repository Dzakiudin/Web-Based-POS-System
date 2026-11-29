package com.dzakiudin.pos;

import android.Manifest;
import android.annotation.SuppressLint;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothSocket;
import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;
import android.util.Base64;
import androidx.core.app.ActivityCompat;
import androidx.core.content.ContextCompat;
import com.getcapacitor.JSArray;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import java.io.OutputStream;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

@CapacitorPlugin(name = "BluetoothPrinter")
public class BluetoothPrinterPlugin extends Plugin {
    private static final UUID SPP_UUID = UUID.fromString("00001101-0000-1000-8000-00805F9B34FB");
    private static final int REQ_BT_PERMISSIONS = 9102;
    private final ExecutorService executor = Executors.newSingleThreadExecutor();

    private BluetoothAdapter getAdapter() {
        BluetoothManager bm = (BluetoothManager) getContext().getSystemService(Context.BLUETOOTH_SERVICE);
        if (bm != null && bm.getAdapter() != null) {
            return bm.getAdapter();
        }
        return BluetoothAdapter.getDefaultAdapter();
    }

    private boolean hasBluetoothConnectPermission() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            return ContextCompat.checkSelfPermission(getContext(), Manifest.permission.BLUETOOTH_CONNECT)
                == PackageManager.PERMISSION_GRANTED;
        }
        return true;
    }

    @PluginMethod
    public void isAvailable(PluginCall call) {
        BluetoothAdapter adapter = getAdapter();
        JSObject ret = new JSObject();
        ret.put("supported", adapter != null);
        ret.put("enabled", adapter != null && adapter.isEnabled());
        ret.put("hasPermission", hasBluetoothConnectPermission());
        call.resolve(ret);
    }

    @PluginMethod
    public void requestBluetoothPermissions(PluginCall call) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            if (!hasBluetoothConnectPermission()) {
                ActivityCompat.requestPermissions(
                    getActivity(),
                    new String[] {
                        Manifest.permission.BLUETOOTH_CONNECT,
                        Manifest.permission.BLUETOOTH_SCAN
                    },
                    REQ_BT_PERMISSIONS
                );
            }
        }
        JSObject ret = new JSObject();
        ret.put("requested", true);
        ret.put("hasPermission", hasBluetoothConnectPermission());
        call.resolve(ret);
    }

    @SuppressLint("MissingPermission")
    @PluginMethod
    public void listBondedDevices(PluginCall call) {
        BluetoothAdapter adapter = getAdapter();
        if (adapter == null) {
            call.reject("Perangkat ini tidak mendukung Bluetooth");
            return;
        }
        if (!adapter.isEnabled()) {
            call.reject("Bluetooth belum diaktifkan. Silakan nyalakan Bluetooth terlebih dahulu.");
            return;
        }
        if (!hasBluetoothConnectPermission()) {
            call.reject("Izin Bluetooth belum diberikan. Ketuk tombol Minta Izin Bluetooth.");
            return;
        }

        try {
            Set<BluetoothDevice> bonded = adapter.getBondedDevices();
            JSArray devices = new JSArray();
            if (bonded != null) {
                for (BluetoothDevice dev : bonded) {
                    JSObject obj = new JSObject();
                    obj.put("name", dev.getName() != null ? dev.getName() : "Perangkat Bluetooth");
                    obj.put("address", dev.getAddress());
                    devices.put(obj);
                }
            }
            JSObject ret = new JSObject();
            ret.put("devices", devices);
            call.resolve(ret);
        } catch (Exception e) {
            call.reject("Gagal membaca daftar perangkat Bluetooth: " + e.getMessage());
        }
    }

    @SuppressLint("MissingPermission")
    @PluginMethod
    public void printRaw(PluginCall call) {
        String address = call.getString("address");
        String base64Data = call.getString("base64Data");

        if (address == null || address.trim().isEmpty()) {
            call.reject("Alamat MAC printer Bluetooth wajib diisi");
            return;
        }
        if (base64Data == null || base64Data.trim().isEmpty()) {
            call.reject("Data struk ESC/POS kosong");
            return;
        }

        BluetoothAdapter adapter = getAdapter();
        if (adapter == null || !adapter.isEnabled()) {
            call.reject("Bluetooth tidak aktif");
            return;
        }
        if (!hasBluetoothConnectPermission()) {
            call.reject("Izin BLUETOOTH_CONNECT belum diberikan");
            return;
        }

        final byte[] payload;
        try {
            payload = Base64.decode(base64Data, Base64.DEFAULT);
        } catch (Exception e) {
            call.reject("Gagal decode data base64 ESC/POS: " + e.getMessage());
            return;
        }

        executor.execute(() -> {
            BluetoothSocket socket = null;
            try {
                BluetoothDevice device = adapter.getRemoteDevice(address.trim());
                try {
                    adapter.cancelDiscovery();
                } catch (Exception ignored) {
                }

                socket = device.createRfcommSocketToServiceRecord(SPP_UUID);
                socket.connect();

                OutputStream os = socket.getOutputStream();
                // Write in 512-byte chunks to prevent thermal printer buffer overflow
                int chunkSize = 512;
                for (int offset = 0; offset < payload.length; offset += chunkSize) {
                    int len = Math.min(chunkSize, payload.length - offset);
                    os.write(payload, offset, len);
                    os.flush();
                    Thread.sleep(25);
                }
                Thread.sleep(180);

                JSObject ret = new JSObject();
                ret.put("success", true);
                ret.put("bytesSent", payload.length);
                call.resolve(ret);
            } catch (Exception e) {
                call.reject("Gagal mencetak ke printer Bluetooth: " + e.getMessage());
            } finally {
                if (socket != null) {
                    try {
                        socket.close();
                    } catch (Exception ignored) {
                    }
                }
            }
        });
    }
}
