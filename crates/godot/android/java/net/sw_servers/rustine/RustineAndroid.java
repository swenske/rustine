// The game's Java on Android: a Godot plugin (named in the package's
// manifest), made before Godot starts the game.
//
// Rustine is GPL-3.0-or-later: see LICENSE.
package net.sw_servers.rustine;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.os.Build;
import android.view.View;

import org.godotengine.godot.Godot;
import org.godotengine.godot.plugin.GodotPlugin;

import java.util.ArrayList;
import java.util.List;

public class RustineAndroid extends GodotPlugin {
    /** What the game asks the system for once, at its first starts. */
    private static final int ASKED = 0x52;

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
        askForBluetooth(activity);
        return null;
    }

    /**
     * Nearby devices (Android 12 and later), else the location a scan
     * needed before: until the player says yes, the game's scans fail and
     * it tries again every second.
     */
    private static void askForBluetooth(Activity activity) {
        if (Build.VERSION.SDK_INT < 23) {
            return;
        }
        String[] wanted = Build.VERSION.SDK_INT >= 31
                ? new String[] {Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT}
                : new String[] {Manifest.permission.ACCESS_FINE_LOCATION};
        List<String> missing = new ArrayList<>();
        for (String permission : wanted) {
            if (activity.checkSelfPermission(permission) != PackageManager.PERMISSION_GRANTED) {
                missing.add(permission);
            }
        }
        if (!missing.isEmpty()) {
            activity.requestPermissions(missing.toArray(new String[0]), ASKED);
        }
    }
}
