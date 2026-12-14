// The game's Java on Android: a Godot plugin (named in the package's
// manifest), made before Godot starts the game, which the game asks
// through Godot (`Engine.get_singleton("RustineAndroid")`,
// crates/godot/src/android.rs).
//
// Rustine is GPL-3.0-or-later: see LICENSE.
package net.sw_servers.rustine;

import android.Manifest;
import android.app.Activity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.view.View;

import org.godotengine.godot.Godot;
import org.godotengine.godot.plugin.GodotPlugin;
import org.godotengine.godot.plugin.UsedByGodot;

import java.util.ArrayList;
import java.util.List;

public class RustineAndroid extends GodotPlugin {
    /** What the game asks the system for, as it asks. */
    private static final int ASKED = 0x52;

    /** The permissions were asked for since the game started. */
    private volatile boolean asked;

    public RustineAndroid(Godot godot) {
        super(godot);
        // The game's library, loaded by Java before Godot loads it as its
        // extension (the same library then): Java hands it its machine
        // (JNI_OnLoad, crates/godot/src/lib.rs), with which btleplug,
        // whose Java comes with this class, reaches the Bluetooth.
        System.loadLibrary("rustine_godot");
    }

    @Override
    public String getPluginName() {
        return "RustineAndroid";
    }

    @Override
    public View onMainCreate(Activity activity) {
        if (!missing(activity).isEmpty()) {
            ask(activity);
        }
        return null;
    }

    /**
     * The name the tablet's owner gave it (Android 7.1 and later), else its
     * maker's and its model's: how the account's trusted devices list it.
     */
    @UsedByGodot
    public String deviceName() {
        Activity activity = getActivity();
        String name = null;
        if (activity != null && Build.VERSION.SDK_INT >= 25) {
            name = Settings.Global.getString(activity.getContentResolver(), Settings.Global.DEVICE_NAME);
        }
        if (name == null || name.trim().isEmpty()) {
            String model = Build.MODEL == null ? "" : Build.MODEL;
            String maker = Build.MANUFACTURER == null ? "" : Build.MANUFACTURER;
            name = model.toLowerCase().startsWith(maker.toLowerCase()) ? model : maker + " " + model;
        }
        return name.trim();
    }

    /**
     * What the Bluetooth lacks: "none" (the tablet has none), "denied" (the
     * player did not allow nearby devices), "off" (turned off), or
     * nothing.
     */
    @UsedByGodot
    public String bluetooth() {
        Activity activity = getActivity();
        if (activity == null) {
            return "";
        }
        BluetoothManager manager = activity.getSystemService(BluetoothManager.class);
        BluetoothAdapter adapter = manager == null ? null : manager.getAdapter();
        if (adapter == null) {
            return "none";
        }
        if (!missing(activity).isEmpty()) {
            return "denied";
        }
        return adapter.isEnabled() ? "" : "off";
    }

    /**
     * What the player's button asks for what the Bluetooth lacks: the
     * permissions again, or the game's page of the system's settings where
     * Android asks no more (twice refused); the system's own question to
     * turn the Bluetooth on.
     */
    @UsedByGodot
    public void fixBluetooth() {
        Activity activity = getActivity();
        if (activity == null) {
            return;
        }
        String lack = bluetooth();
        runOnUiThread(() -> {
            if (lack.equals("denied")) {
                boolean again = !asked;
                for (String permission : missing(activity)) {
                    again |= activity.shouldShowRequestPermissionRationale(permission);
                }
                if (again) {
                    ask(activity);
                } else {
                    Intent settings = new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            Uri.fromParts("package", activity.getPackageName(), null));
                    activity.startActivity(settings);
                }
            } else if (lack.equals("off")) {
                activity.startActivity(new Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE));
            }
        });
    }

    /**
     * Nearby devices (Android 12 and later), else the location a scan
     * needed before: until the player says yes, the game's scans fail and
     * it tries again every second.
     */
    private static List<String> missing(Activity activity) {
        List<String> missing = new ArrayList<>();
        String[] wanted = Build.VERSION.SDK_INT >= 31
                ? new String[] {Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT}
                : new String[] {Manifest.permission.ACCESS_FINE_LOCATION};
        for (String permission : wanted) {
            if (activity.checkSelfPermission(permission) != PackageManager.PERMISSION_GRANTED) {
                missing.add(permission);
            }
        }
        return missing;
    }

    private void ask(Activity activity) {
        asked = true;
        activity.requestPermissions(missing(activity).toArray(new String[0]), ASKED);
    }
}
