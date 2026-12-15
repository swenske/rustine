// The game's Java on Android: a Godot plugin (named in the package's
// manifest), made before Godot starts the game, which the game asks
// through Godot (`Engine.get_singleton("RustineAndroid")`,
// crates/godot/src/android.rs).
//
// Rustine is GPL-3.0-or-later: see LICENSE.
package net.sw_servers.rustine;

import android.Manifest;
import android.app.Activity;
import android.app.PendingIntent;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothManager;
import android.content.BroadcastReceiver;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.view.View;

import org.godotengine.godot.Godot;
import org.godotengine.godot.plugin.GodotPlugin;
import org.godotengine.godot.plugin.UsedByGodot;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

public class RustineAndroid extends GodotPlugin {
    /** What the game asks the system for, as it asks. */
    private static final int ASKED = 0x52;

    /** The permissions were asked for since the game started. */
    private volatile boolean asked;

    /** What the system says of an update handed to it to install. */
    private static final String INSTALLED = "net.sw_servers.rustine.INSTALLED";

    /** What it last said, for the game to read once (`installStatus`). */
    private volatile String installed = "";

    /** Its words are listened to (from the first update handed). */
    private boolean listening;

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
     * A copy of the game's file `path` (a ride's .fit) in the tablet's
     * downloads, where the player and a browser's page find it (Android
     * 10 and later; before, the game's own downloads, which need no
     * permission): the folder's name as the tablet's files show it, else
     * "!" and why not.
     */
    @UsedByGodot
    public String toDownloads(String path) {
        Activity activity = getActivity();
        if (activity == null) {
            return "!no activity";
        }
        File file = new File(path);
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                ContentResolver resolver = activity.getContentResolver();
                ContentValues values = new ContentValues();
                values.put(MediaStore.Downloads.DISPLAY_NAME, file.getName());
                values.put(MediaStore.Downloads.MIME_TYPE, "application/octet-stream");
                values.put(MediaStore.Downloads.IS_PENDING, 1);
                Uri uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
                if (uri == null) {
                    return "!the downloads took no file";
                }
                try (InputStream in = new FileInputStream(file);
                        OutputStream out = resolver.openOutputStream(uri)) {
                    copy(in, out);
                }
                values.clear();
                values.put(MediaStore.Downloads.IS_PENDING, 0);
                resolver.update(uri, values, null, null);
                return Environment.DIRECTORY_DOWNLOADS;
            }
            File dir = activity.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
            if (dir == null || !(dir.isDirectory() || dir.mkdirs())) {
                return "!no downloads";
            }
            try (InputStream in = new FileInputStream(file);
                    OutputStream out = new FileOutputStream(new File(dir, file.getName()))) {
                copy(in, out);
            }
            return "Android/data/" + activity.getPackageName() + "/files/" + Environment.DIRECTORY_DOWNLOADS;
        } catch (Exception e) {
            return "!" + e;
        }
    }

    /**
     * A copy, among the game's own files, of the document the system's
     * window chose (`uri`, "content://…"), under the name the document
     * says: its path, else "!" and why not.
     */
    @UsedByGodot
    public String copyChosen(String uri) {
        Activity activity = getActivity();
        if (activity == null) {
            return "!no activity";
        }
        try {
            Uri document = Uri.parse(uri);
            ContentResolver resolver = activity.getContentResolver();
            String name = null;
            try (Cursor cursor = resolver.query(document,
                    new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
                if (cursor != null && cursor.moveToFirst()) {
                    name = cursor.getString(0);
                }
            }
            if (name == null || name.isEmpty()) {
                name = "chosen";
            }
            // Nothing of the name climbs out of the folder.
            name = new File(name).getName();
            File dir = new File(activity.getCacheDir(), "chosen");
            if (!(dir.isDirectory() || dir.mkdirs())) {
                return "!no folder for it";
            }
            File copy = new File(dir, name);
            try (InputStream in = resolver.openInputStream(document);
                    OutputStream out = new FileOutputStream(copy)) {
                if (in == null) {
                    return "!the document does not open";
                }
                copy(in, out);
            }
            return copy.getAbsolutePath();
        } catch (Exception e) {
            return "!" + e;
        }
    }

    /**
     * Writes `text` into the document the system's window made (`uri`,
     * "content://…"), in place of what it held: "" once done, else "!"
     * and why not.
     */
    @UsedByGodot
    public String writeChosen(String uri, String text) {
        Activity activity = getActivity();
        if (activity == null) {
            return "!no activity";
        }
        try (OutputStream out = activity.getContentResolver().openOutputStream(Uri.parse(uri), "wt")) {
            if (out == null) {
                return "!the document does not open";
            }
            out.write(text.getBytes(java.nio.charset.StandardCharsets.UTF_8));
            return "";
        } catch (Exception e) {
            return "!" + e;
        }
    }

    /**
     * Hands Android the version of the game downloaded and checked
     * (`path`, among the game's files), which it installs over this one
     * once the player says yes, and only if it is signed with the same
     * key: "" once handed (what came of it, `installStatus`), "!sources"
     * where Rustine may not install apps yet (Android's page for that is
     * then shown), else "!" and why not.
     */
    @UsedByGodot
    public String installUpdate(String path) {
        Activity activity = getActivity();
        if (activity == null) {
            return "!no activity";
        }
        PackageManager manager = activity.getPackageManager();
        if (Build.VERSION.SDK_INT >= 26 && !manager.canRequestPackageInstalls()) {
            activity.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + activity.getPackageName())));
            return "!sources";
        }
        listen(activity);
        installed = "";
        File file = new File(path);
        PackageInstaller installer = manager.getPackageInstaller();
        PackageInstaller.SessionParams params =
                new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        params.setAppPackageName(activity.getPackageName());
        params.setSize(file.length());
        int id;
        try {
            id = installer.createSession(params);
        } catch (Exception e) {
            return "!" + e;
        }
        try (PackageInstaller.Session session = installer.openSession(id)) {
            try (InputStream in = new FileInputStream(file);
                    OutputStream out = session.openWrite("rustine.apk", 0, file.length())) {
                copy(in, out);
                session.fsync(out);
            }
            // Mutable: the system writes what came of it into the intent.
            Intent said = new Intent(INSTALLED).setPackage(activity.getPackageName());
            int flags = PendingIntent.FLAG_UPDATE_CURRENT
                    | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
            session.commit(PendingIntent.getBroadcast(activity, id, said, flags).getIntentSender());
            return "";
        } catch (Exception e) {
            try {
                installer.abandonSession(id);
            } catch (Exception gone) {
                // Already gone.
            }
            return "!" + e;
        }
    }

    /**
     * What the system said of the update handed to it since the game last
     * asked: "" nothing, "aborted" the player said no, "conflict" another
     * key signed the game installed (or it is newer), "failed" and why.
     */
    @UsedByGodot
    public String installStatus() {
        String said = installed;
        installed = "";
        return said;
    }

    private void listen(Activity activity) {
        if (listening) {
            return;
        }
        listening = true;
        BroadcastReceiver receiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
                switch (status) {
                    case PackageInstaller.STATUS_PENDING_USER_ACTION:
                        // The system's window that asks the player.
                        Intent ask = intent.getParcelableExtra(Intent.EXTRA_INTENT);
                        Activity shown = getActivity();
                        if (ask != null && shown != null) {
                            shown.startActivity(ask);
                        }
                        break;
                    case PackageInstaller.STATUS_SUCCESS:
                        installed = "done";
                        break;
                    case PackageInstaller.STATUS_FAILURE_ABORTED:
                        installed = "aborted";
                        break;
                    case PackageInstaller.STATUS_FAILURE_CONFLICT:
                        installed = "conflict";
                        break;
                    default:
                        String message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
                        installed = "failed " + status + (message == null ? "" : " " + message);
                }
            }
        };
        IntentFilter filter = new IntentFilter(INSTALLED);
        if (Build.VERSION.SDK_INT >= 33) {
            activity.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED);
        } else {
            activity.registerReceiver(receiver, filter);
        }
    }

    private static void copy(InputStream in, OutputStream out) throws java.io.IOException {
        if (out == null) {
            throw new java.io.IOException("nowhere to write");
        }
        byte[] buffer = new byte[64 * 1024];
        for (int n; (n = in.read(buffer)) > 0; ) {
            out.write(buffer, 0, n);
        }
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
