package io.github.m_compressors.mbook;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ProviderInfo;
import android.content.pm.ResolveInfo;
import android.database.Cursor;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Process;
import android.provider.OpenableColumns;
import android.util.Log;
import android.view.ActionMode;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;
import android.webkit.MimeTypeMap;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

import dev.gpui.mobile.GpuiInputActivity;

/**
 * The activity of mbook: the activity of gpui-mobile, which also receives the
 * documents other apps open or share with mbook.
 *
 * A document comes as a content URI that only this activity may read, and
 * only while it holds the intent. Each one is copied into the cache of the
 * application on a thread of its own, and its path waits in a queue until
 * the interface takes it with {@link #takeOpened()}.
 *
 * It also shows the floating toolbar of a selection in a text, which GPUI
 * draws itself: the interface gives the items and where the selection is,
 * and hears back which item was chosen through
 * {@link #nativeSelectionItem(int)}.
 */
public class MbookActivity extends GpuiInputActivity {
    private static final String TAG = "mbook";

    /** The paths of the copies the interface has not taken yet. */
    private static final List<String> OPENED = new ArrayList<>();

    /** The number of the next folder of a copy. */
    private static int next;

    /** What {@link #nativeSelectionItem(int)} is told when the toolbar went away without a choice. */
    private static final int DISMISSED = -1;
    /** The id of the first item an app of {@code PROCESS_TEXT} adds; the interface's are below. */
    private static final int OTHER_APPS = 1000;

    // The toolbar of the selection; read and written on the thread of the activity only.
    /** The toolbar while it is shown. */
    private static ActionMode selectionMode;
    /** Where the selection is, in pixels of the window. */
    private static final Rect selectionBounds = new Rect();
    /** The labels of the items of the interface, in order. */
    private static String[] selectionLabels = new String[0];
    /** The selected text, for the apps of {@code PROCESS_TEXT}. */
    private static String selectionText = "";

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        // A recreated activity gets its old intent again: it was taken.
        if (state == null) {
            receive(this, getIntent());
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        receive(this, intent);
    }

    /**
     * Ends the process once the activity is gone. The interface runs on a
     * thread that android-activity starts for one activity and stops when it
     * is destroyed, which {@code super.onDestroy()} waits for; GPUI cannot
     * start again in the same process on the thread of a new activity, whose
     * window would stay black. Without the process, the next start is a
     * fresh one.
     */
    @Override
    protected void onDestroy() {
        super.onDestroy();
        Process.killProcess(Process.myPid());
    }

    /**
     * The paths of the documents copied since the last call, one per line,
     * or an empty string. Called by the interface.
     */
    public static String takeOpened() {
        synchronized (OPENED) {
            String paths = String.join("\n", OPENED);
            OPENED.clear();
            return paths;
        }
    }

    /**
     * Shows the share sheet of the system with the file at {@code path}, in
     * the folder of shared files, called {@code title}. Called by the
     * interface on its own thread: the sheet is started on the thread of
     * the activity, and the call returns at once, so that the thread of the
     * interface never waits for the activity, which may be waiting for it.
     *
     * @return whether the file can be shared
     */
    public static boolean share(Activity activity, String path, String title) {
        File file = new File(path);
        Uri uri = MbookFiles.uriFor(activity, file);
        if (uri == null || !file.isFile()) {
            Log.w(TAG, "not a shared file: " + path);
            return false;
        }
        Intent send = new Intent(Intent.ACTION_SEND)
                .setType(MbookFiles.typeOf(file.getName()))
                .putExtra(Intent.EXTRA_STREAM, uri)
                .putExtra(Intent.EXTRA_SUBJECT, title)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        // The chooser passes the grant on to the app chosen through the clip.
        send.setClipData(ClipData.newRawUri(file.getName(), uri));
        Intent chooser = Intent.createChooser(send, title)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        activity.runOnUiThread(() -> {
            try {
                activity.startActivity(chooser);
            } catch (ActivityNotFoundException e) {
                Log.w(TAG, "no app can receive " + path, e);
            }
        });
        return true;
    }

    /**
     * Offers {@code text} to the share sheet of the system. Called by the
     * interface on its own thread; the sheet is started on the thread of the
     * activity.
     */
    public static void shareText(Activity activity, String text) {
        Intent send = new Intent(Intent.ACTION_SEND)
                .setType("text/plain")
                .putExtra(Intent.EXTRA_TEXT, text);
        Intent chooser = Intent.createChooser(send, null);
        activity.runOnUiThread(() -> start(activity, chooser));
    }

    /**
     * Shows the floating toolbar of a selection over {@code left, top, right,
     * bottom}, in pixels of the window, with the items {@code labels}, one
     * per line, and after them those other apps offer for {@code text}. A
     * toolbar that is shown takes the new items and place. Called by the
     * interface on its own thread.
     */
    public static void showSelectionMenu(Activity activity, float left, float top,
            float right, float bottom, String labels, String text) {
        activity.runOnUiThread(() -> {
            selectionBounds.set(Math.round(left), Math.round(top),
                    Math.round(right), Math.round(bottom));
            selectionLabels = labels.isEmpty() ? new String[0] : labels.split("\n", -1);
            selectionText = text;
            if (selectionMode != null) {
                selectionMode.invalidate();
                selectionMode.invalidateContentRect();
                return;
            }
            View view = activity.getWindow().getDecorView();
            selectionMode = view.startActionMode(
                    new SelectionToolbar(activity), ActionMode.TYPE_FLOATING);
            if (selectionMode == null) {
                Log.w(TAG, "the toolbar of the selection could not be shown");
            }
        });
    }

    /**
     * Takes the toolbar of the selection away, without telling the
     * interface, which asked for it. Called by the interface on its own
     * thread.
     */
    public static void hideSelectionMenu(Activity activity) {
        activity.runOnUiThread(() -> {
            ActionMode mode = selectionMode;
            selectionMode = null;
            if (mode != null) {
                mode.finish();
            }
        });
    }

    /**
     * Tells the interface which item of the toolbar was chosen, counted from
     * 0, or {@link #DISMISSED}. Implemented by {@code mbook-android}.
     */
    private static native void nativeSelectionItem(int item);

    /** Starts {@code intent} from {@code activity}, or logs why it cannot be. */
    private static void start(Activity activity, Intent intent) {
        try {
            activity.startActivity(intent);
        } catch (RuntimeException e) {
            // No app takes it, or the text is too large to hand over.
            Log.w(TAG, "could not start " + intent, e);
        }
    }

    /** The floating toolbar of a selection of the interface. */
    private static final class SelectionToolbar extends ActionMode.Callback2 {
        private final Activity activity;

        SelectionToolbar(Activity activity) {
            this.activity = activity;
        }

        @Override
        public boolean onCreateActionMode(ActionMode mode, Menu menu) {
            fill(menu);
            return true;
        }

        @Override
        public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
            fill(menu);
            return true;
        }

        @Override
        public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
            Intent intent = item.getIntent();
            if (intent != null) {
                start(activity, intent);
                mode.finish();
            } else {
                nativeSelectionItem(item.getItemId());
            }
            return true;
        }

        @Override
        public void onDestroyActionMode(ActionMode mode) {
            // A toolbar the interface took away is no longer selectionMode.
            if (mode == selectionMode) {
                selectionMode = null;
                nativeSelectionItem(DISMISSED);
            }
        }

        @Override
        public void onGetContentRect(ActionMode mode, View view, Rect outRect) {
            outRect.set(selectionBounds);
        }

        /** The items of the interface, then those other apps offer for the text. */
        private void fill(Menu menu) {
            menu.clear();
            for (int i = 0; i < selectionLabels.length; i++) {
                menu.add(Menu.NONE, i, i, selectionLabels[i])
                        .setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM);
            }
            if (selectionText.isEmpty()) {
                return;
            }
            PackageManager manager = activity.getPackageManager();
            Intent process = new Intent(Intent.ACTION_PROCESS_TEXT).setType("text/plain");
            List<ResolveInfo> apps = textProcessors(manager, process);
            for (int i = 0; i < apps.size(); i++) {
                ResolveInfo app = apps.get(i);
                Intent intent = new Intent(process)
                        .setClassName(app.activityInfo.packageName, app.activityInfo.name)
                        .putExtra(Intent.EXTRA_PROCESS_TEXT, selectionText)
                        .putExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, true);
                menu.add(Menu.NONE, OTHER_APPS + i, selectionLabels.length + i,
                        app.loadLabel(manager))
                        .setIntent(intent)
                        .setShowAsAction(MenuItem.SHOW_AS_ACTION_NEVER);
            }
        }
    }

    /** The activities of other apps that take text to look up or translate. */
    @SuppressWarnings("deprecation")
    private static List<ResolveInfo> textProcessors(PackageManager manager, Intent intent) {
        if (Build.VERSION.SDK_INT >= 33) {
            return manager.queryIntentActivities(intent, PackageManager.ResolveInfoFlags.of(0));
        }
        return manager.queryIntentActivities(intent, 0);
    }

    /** A document handed over: the name it is shown with, and its open stream. */
    private static final class Document {
        final String name;
        final InputStream input;
        final Uri uri;

        Document(String name, InputStream input, Uri uri) {
            this.name = name;
            this.input = input;
            this.uri = uri;
        }
    }

    /**
     * Queues the documents {@code intent} hands over, copied into the cache.
     *
     * The streams are opened here, on the thread of the activity that got
     * the intent: the permission to read a document lasts as long as that
     * activity, and an open stream stays readable after it. The copying is
     * done on a thread of its own.
     */
    static void receive(Context context, Intent intent) {
        List<Uri> uris = documents(intent);
        if (uris.isEmpty()) {
            return;
        }
        ContentResolver resolver = context.getContentResolver();
        File cache = new File(context.getCacheDir(), "opened");
        List<Document> documents = new ArrayList<>();
        for (Uri uri : uris) {
            if (!foreign(context, uri)) {
                Log.w(TAG, "not a document of another app: " + uri);
                continue;
            }
            try {
                InputStream input = resolver.openInputStream(uri);
                if (input == null) {
                    throw new IOException("the provider gave no stream");
                }
                documents.add(new Document(name(resolver, uri), input, uri));
            } catch (IOException | SecurityException e) {
                Log.w(TAG, "could not open the document " + uri, e);
            }
        }
        new Thread(() -> {
            for (Document document : documents) {
                try (InputStream input = document.input) {
                    File copy = copy(input, document.name, cache);
                    synchronized (OPENED) {
                        OPENED.add(copy.getAbsolutePath());
                    }
                } catch (IOException e) {
                    Log.w(TAG, "could not read the document " + document.uri, e);
                }
            }
        }, "mbook-open").start();
    }

    /**
     * Whether {@code uri} names a document of another app, which mbook may
     * read for the app that handed it over: a {@code content:} URI of a
     * provider of another package, or a {@code file:} URI outside the
     * private storage of mbook. Any other app can start
     * {@link OpenActivity}, and mbook reads what it is given with its own
     * permissions, so a URI of its own provider or of its own files would
     * let that app have mbook copy and open what the app itself cannot read.
     */
    static boolean foreign(Context context, Uri uri) {
        String scheme = uri.getScheme();
        if (ContentResolver.SCHEME_CONTENT.equals(scheme)) {
            String authority = uri.getAuthority();
            if (authority == null) {
                return false;
            }
            ProviderInfo provider = provider(context.getPackageManager(), authority);
            // A provider that does not resolve, or that mbook cannot see,
            // belongs to another package.
            return provider == null || !context.getPackageName().equals(provider.packageName);
        }
        if (ContentResolver.SCHEME_FILE.equals(scheme)) {
            String path = uri.getPath();
            if (path == null) {
                return false;
            }
            try {
                // Canonical paths: symbolic links such as /data/data/<package>,
                // /sdcard or /proc/self/fd/<n> lead to where the file is.
                String file = new File(path).getCanonicalPath();
                File[] privateRoots = {
                    context.getDataDir(),
                    context.createDeviceProtectedStorageContext().getDataDir(),
                };
                for (File root : privateRoots) {
                    String folder = root.getCanonicalPath();
                    if (file.equals(folder) || file.startsWith(folder + File.separator)) {
                        return false;
                    }
                }
                return true;
            } catch (IOException e) {
                return false;
            }
        }
        return false;
    }

    @SuppressWarnings("deprecation")
    private static ProviderInfo provider(PackageManager manager, String authority) {
        if (Build.VERSION.SDK_INT >= 33) {
            return manager.resolveContentProvider(
                    authority, PackageManager.ComponentInfoFlags.of(0));
        }
        return manager.resolveContentProvider(authority, 0);
    }

    /** The documents an intent to view or to send hands over. */
    private static List<Uri> documents(Intent intent) {
        List<Uri> uris = new ArrayList<>();
        if (intent == null || intent.getAction() == null) {
            return uris;
        }
        switch (intent.getAction()) {
            case Intent.ACTION_VIEW:
                if (intent.getData() != null) {
                    uris.add(intent.getData());
                }
                break;
            case Intent.ACTION_SEND: {
                Uri uri = stream(intent);
                if (uri != null) {
                    uris.add(uri);
                }
                break;
            }
            case Intent.ACTION_SEND_MULTIPLE: {
                List<Uri> streams = streams(intent);
                if (streams != null) {
                    uris.addAll(streams);
                }
                break;
            }
            default:
                break;
        }
        return uris;
    }

    @SuppressWarnings("deprecation")
    private static Uri stream(Intent intent) {
        if (Build.VERSION.SDK_INT >= 33) {
            return intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
        }
        return intent.getParcelableExtra(Intent.EXTRA_STREAM);
    }

    @SuppressWarnings("deprecation")
    private static List<Uri> streams(Intent intent) {
        if (Build.VERSION.SDK_INT >= 33) {
            return intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri.class);
        }
        return intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
    }

    /**
     * Copies {@code input} into a new folder under {@code cache} as
     * {@code name}, and returns the copy.
     */
    private static File copy(InputStream input, String name, File cache) throws IOException {
        File folder;
        synchronized (OPENED) {
            folder = new File(cache, Integer.toString(next++));
        }
        if (!folder.isDirectory() && !folder.mkdirs()) {
            throw new IOException("could not create " + folder);
        }
        File copy = new File(folder, name);
        try (OutputStream output = new FileOutputStream(copy)) {
            byte[] buffer = new byte[64 * 1024];
            int read;
            while ((read = input.read(buffer)) != -1) {
                output.write(buffer, 0, read);
            }
        }
        return copy;
    }

    /**
     * The name a document is shown with, which carries the extension the
     * importer reads the format from; never a path.
     */
    private static String name(ContentResolver resolver, Uri uri) {
        String name = null;
        try (Cursor cursor = resolver.query(
                uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                name = cursor.getString(0);
            }
        } catch (RuntimeException e) {
            // A provider that cannot be asked: the last part of the URI is used.
        }
        if (name == null || name.isEmpty()) {
            name = uri.getLastPathSegment();
        }
        if (name == null || name.isEmpty()) {
            name = "book";
        }
        name = new File(name).getName();
        if (name.indexOf('.') < 0) {
            String extension = MimeTypeMap.getSingleton()
                    .getExtensionFromMimeType(resolver.getType(uri));
            if (extension != null) {
                name = name + "." + extension;
            }
        }
        return name;
    }
}
