// Bridge for sessions whose extension still launches GJS (it was loaded before
// the native host existed): hands the trusted Wayland socket on to the native
// widgets-host and lives exactly as long as it does.
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GLibUnix from 'gi://GLibUnix';
import System from 'system';

const root = GLib.path_get_dirname(GLib.path_get_dirname(GLib.filename_from_uri(import.meta.url)[0]));
const launcher = new Gio.SubprocessLauncher({flags: Gio.SubprocessFlags.NONE});
const fd = Number(GLib.getenv('WAYLAND_SOCKET'));
if (Number.isInteger(fd))
    launcher.take_fd(fd, fd);
const proc = launcher.spawnv([GLib.build_filenamev([root, 'target', 'release', 'widgets-host'])]);
const loop = new GLib.MainLoop(null, false);
let status = 1;
proc.wait_async(null, () => {
    status = proc.get_if_exited() ? proc.get_exit_status() : 1;
    loop.quit();
});
for (const sig of [1, 2, 15])
    GLibUnix.signal_add(GLib.PRIORITY_DEFAULT, sig, () => proc.send_signal(sig) ?? true);
loop.run();
System.exit(status);
