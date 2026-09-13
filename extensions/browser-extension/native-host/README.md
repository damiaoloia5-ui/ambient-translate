# Native host dev install (Chrome + Edge)

The broker executable doubles as the native messaging host
(`--native-host` is not needed: the browser passes no arguments, and
the exe detects native-messaging stdin framing; the default model dirs
are repo-relative, so the host must be run with the repo root as the
working directory — the manifest below pins `path` to the debug exe
and Chrome launches it with the manifest's own directory as cwd, so we
generate a tiny launcher directory instead).

## One-time setup

1. Build everything (from repo root):

   ```powershell
   cargo build -p ambient-broker
   engines\translation\ct2\build.bat
   copy engines\translation\ct2\build\Release\ct2-host.dll target\debug\
   copy engines\translation\ct2\build\Release\ctranslate2.dll target\debug\
   copy engines\translation\ct2\build\Release\cudnn64_9.dll target\debug\
   copy engines\translation\ct2\build\Release\libiomp5md.dll target\debug\
   ```

2. Load the extension (Chrome/Edge → extensions → developer mode →
   load unpacked → `extensions/browser-extension/dist`) and copy the
   extension ID into
   `extensions/browser-extension/native-host/com.ambient_translate.json`
   (`allowed_origins`).

3. Register the host manifest in the Windows registry (per browser):

   ```powershell
   $manifest = "D:\AIProjects\ambient-translate\extensions\browser-extension\native-host\com.ambient_translate.json"
   # Chrome
   reg add "HKCU\Software\Google\Chrome\NativeMessagingHosts\com.ambient_translate" /ve /t REG_SZ /d $manifest /f
   # Edge
   reg add "HKCU\Software\Microsoft\Edge\NativeMessagingHosts\com.ambient_translate" /ve /t REG_SZ /d $manifest /f
   ```

## Working-directory note

Chrome launches native hosts with cwd = the host's own directory. The
broker resolves the spm/ct2 models relative to cwd; the manifest's
`path` therefore points at a launcher copy in this directory
(`host-launcher.cmd` style wrappers are avoided — instead the exe
accepts absolute dirs via defaults derived from its own location).
Dev workaround until the P4 installer writes absolute paths: run the
broker once from the repo root to warm nothing (no state), and set the
`AMBIENT_HOME` environment variable to the repo root for the browser
process, or edit the manifest path to a small `cmd /c`-free wrapper exe
built in P4.

The P4 Windows shell installer resolves this properly by writing
absolute model paths into the host manifest at install time.
