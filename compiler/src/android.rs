//! Apps for Android: `cm build --android`. `selfhost/android.cm` does the same.
//!
//! An app is a package (an APK, which is a ZIP) with the program as a library in it. The `clang` of the NDK
//! makes the library, `aapt2` puts the manifest in the form of Android, and `apksigner` signs the package.
//! Nothing in it is packed smaller, and each file starts where Android can use it without a copy.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::json::{self, Json};
use crate::{Cc, file_stem, folder_of, read_source};

/// The classes in `android/*.java`, as Android runs them, in base64. `tools/android-classes.sh` makes them.
const CLASSES: &str = include_str!("android/classes.txt");
/// The kinds of processors that there are apps for, and what they are for the C compiler.
const ABIS: [(&str, &str); 2] = [("arm64-v8a", "aarch64-linux-android26"), ("x86_64", "x86_64-linux-android26")];
const KEYS: [&str; 7] = ["name", "id", "version", "icon", "background", "permissions", "abis"];
/// The oldest platform that knows all that is in the manifest: Android 14.
const PLATFORM: u32 = 34;

/// What an app is, besides its program: what is in `notes.android.json`, next to `notes.cm`.
pub struct App {
    /// That file.
    file: String,
    name: String,
    id: String,
    version: String,
    code: u32,
    icon: Option<String>,
    background: String,
    permissions: Vec<String>,
    pub abis: Vec<&'static str>,
}

impl App {
    pub fn read(input: &str) -> Result<App, String> {
        let input = input.replace('\\', "/");
        let stem = file_stem(&input);
        let file = format!("{}{stem}.android.json", folder_of(&input));
        let mut app = App {
            name: stem.to_string(),
            id: format!("cm.app.{}", as_id(stem)),
            version: "1.0".into(),
            code: 1_000_000,
            icon: None,
            background: "#ffffff".into(),
            permissions: Vec::new(),
            abis: vec![ABIS[0].0],
            file,
        };
        if Path::new(&app.file).exists() {
            let text = read_source(&app.file)?;
            app.settings(text.strip_prefix('\u{feff}').unwrap_or(&text))?;
        }
        Ok(app)
    }

    fn settings(&mut self, text: &str) -> Result<(), String> {
        let file = self.file.clone();
        let Json::Object(all) = json::parse(text).ok_or(format!("`{file}` is not JSON: maybe a comma is missing, or there is one too many"))? else {
            return Err(format!("`{file}` has to be an object, like {{\"name\": \"Notes\"}}"));
        };
        for (key, value) in &all {
            if !KEYS.contains(&key.as_str()) {
                return Err(format!("`{key}` in `{file}` is not known: there are `{}`", KEYS.join("`, `")));
            }
            let wrong = |what: &str| Err(format!("`{key}` in `{file}` has to be {what}"));
            if matches!(key.as_str(), "permissions" | "abis") {
                let Json::List(items) = value else { return wrong("a list of texts") };
                let Some(items) = items.iter().map(Json::text).collect::<Option<Vec<&str>>>() else { return wrong("a list of texts") };
                if key == "permissions" {
                    if let Some(p) = items.iter().find(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')) {
                        return Err(format!("`{p}` in `{file}` is not a permission: they are like `INTERNET`"));
                    }
                    // Those of Android are known by their short names.
                    self.permissions = items.iter().map(|p| if p.contains('.') { p.to_string() } else { format!("android.permission.{p}") }).collect();
                    continue;
                }
                self.abis.clear();
                for item in items {
                    let Some((abi, _)) = ABIS.iter().find(|a| a.0 == item) else { return wrong("a list of `arm64-v8a` and `x86_64`") };
                    if !self.abis.contains(abi) {
                        self.abis.push(abi);
                    }
                }
                if self.abis.is_empty() {
                    return wrong("a list of `arm64-v8a` and `x86_64`");
                }
                continue;
            }
            let Some(text) = value.text() else { return wrong("a text") };
            match key.as_str() {
                "name" if text.trim().is_empty() || text.chars().any(|c| c < ' ' || c == '\u{7f}') => return wrong("one line of text"),
                "name" => self.name = text.to_string(),
                "id" if !is_id(text) => return wrong("like `org.example.notes`: names of `a` to `z`, digits and `_`, with a dot between them"),
                "id" => self.id = text.to_string(),
                "version" => match version_code(text) {
                    Some(code) => (self.version, self.code) = (text.to_string(), code),
                    None => return wrong("like `1.2.0`: up to three numbers, the first at most 2099 and the others at most 999"),
                },
                "icon" => {
                    let path = if Path::new(text).is_absolute() { text.to_string() } else { format!("{}{text}", folder_of(&file)) };
                    let picture = std::fs::read(&path).map_err(|_| format!("cannot read `{path}`, the `icon` in `{file}`"))?;
                    if !picture.starts_with(b"\x89PNG\r\n\x1a\n") {
                        return Err(format!("`{path}`, the `icon` in `{file}`, is not a PNG picture"));
                    }
                    self.icon = Some(path);
                }
                _ if text.len() != 7 || !text.starts_with('#') || !text[1..].bytes().all(|b| b.is_ascii_hexdigit()) => return wrong("a color like `#204060`"),
                _ => self.background = text.to_string(),
            }
        }
        Ok(())
    }

    /// For a program that uses the network: without the permission, all it gets on a phone is an error.
    pub fn check_network(&self) {
        if !self.permissions.iter().any(|p| p == "android.permission.INTERNET") {
            eprintln!("note: Android lets this program use the network only with \"permissions\": [\"INTERNET\"] in `{}`", self.file);
        }
    }

    /// The only kind of processor, for one library.
    pub fn abi(&self) -> Result<&'static str, String> {
        match self.abis[..] {
            [abi] => Ok(abi),
            _ => Err(format!("a library is for one kind of processor, and `abis` in `{}` has several", self.file)),
        }
    }

    fn manifest(&self) -> String {
        // Android takes `@` and `?` at the start for the name of something else.
        let mut name = self.name.replace('\\', "\\\\");
        if name.starts_with(['@', '?']) {
            name.insert(0, '\\');
        }
        let name = name.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
        let permissions: String = self.permissions.iter().map(|p| format!("    <uses-permission android:name=\"{p}\" />\n")).collect();
        let icon = if self.icon.is_some() { " android:icon=\"@mipmap/icon\"" } else { "" };
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{}" android:versionCode="{}" android:versionName="{}">
{permissions}    <uses-feature android:glEsVersion="0x00020000" android:required="true" />
    <application android:label="{name}"{icon} android:extractNativeLibs="false" android:theme="@android:style/Theme.Material.NoActionBar">
        <activity android:name="cm.app.CmActivity" android:exported="true" android:launchMode="singleTask"
            android:configChanges="orientation|screenSize|screenLayout|smallestScreenSize|keyboard|keyboardHidden|navigation|uiMode|grammaticalGender|density|fontScale|locale|layoutDirection|touchscreen|colorMode|fontWeightAdjustment|mcc|mnc"
            android:windowSoftInputMode="adjustResize|stateHidden">
            <meta-data android:name="android.app.lib_name" android:value="main" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#,
            self.id, self.code, self.version
        )
    }

    /// Writes the package `out` with the files `libraries`, whose names there are known already. `dir` is for other files.
    pub fn pack(&self, sdk: &Sdk, dir: &Path, libraries: Vec<(String, PathBuf)>, out: &Path) -> Result<(), String> {
        let read = |path: &Path| std::fs::read(path).map_err(|e| format!("cannot read `{}`: {e}", path.display()));
        let write = |path: &Path, bytes: &[u8]| std::fs::write(path, bytes).map_err(|e| format!("cannot write `{}`: {e}", path.display()));
        let folder = |name: &str| {
            let path = dir.join(name);
            std::fs::create_dir_all(&path).map_err(|e| format!("cannot create `{}`: {e}", path.display()))?;
            Ok::<PathBuf, String>(path)
        };
        let (manifest, made) = (dir.join("AndroidManifest.xml"), folder("made")?);
        write(&manifest, self.manifest().as_bytes())?;
        let mut link = Command::new(&sdk.aapt2);
        link.args(["link", "--output-to-dir", "--min-sdk-version", "26", "--target-sdk-version", "34", "-I"]).arg(&sdk.platform);
        link.arg("--manifest").arg(&manifest).arg("-o").arg(&made);
        if let Some(icon) = &self.icon {
            // A square picture fills all of the icon that can be seen. The phone cuts it to its own shape.
            let picture = "<adaptive-icon xmlns:android=\"http://schemas.android.com/apk/res/android\">\n    \
                           <background><color android:color=\"BACKGROUND\" /></background>\n    \
                           <foreground><inset android:drawable=\"@drawable/picture\" android:inset=\"16.67%\" /></foreground>\n\
                           </adaptive-icon>\n";
            write(&folder("res/mipmap-anydpi")?.join("icon.xml"), picture.replace("BACKGROUND", &self.background).as_bytes())?;
            write(&folder("res/drawable-nodpi")?.join("picture.png"), &read(Path::new(icon))?)?;
            let flat = dir.join("resources.zip");
            tool("aapt2", Command::new(&sdk.aapt2).args(["compile", "--dir"]).arg(dir.join("res")).arg("-o").arg(&flat))?;
            link.arg(&flat);
        }
        tool("aapt2", &mut link)?;
        let mut files = vec![("classes.dex".to_string(), classes())];
        for path in all_files(&made)? {
            let name = path.strip_prefix(&made).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            files.push((name, read(&path)?));
        }
        for (name, path) in libraries {
            files.push((name, read(&path)?));
        }
        files.sort();
        let (plain, signed) = (dir.join("plain.apk"), dir.join("signed.apk"));
        write(&plain, &package(&files))?;
        let key = sdk.key()?;
        let mut sign = Command::new(&sdk.java);
        sign.arg("-jar").arg(&sdk.apksigner).args(["sign", "--ks", &key, "--ks-pass", "pass:android", "--key-pass", "pass:android", "--out"]);
        tool("apksigner", sign.arg(&signed).arg(&plain))?;
        write(out, &read(&signed)?)
    }
}

/// Runs a tool of Android; the error is what it wrote.
fn tool(name: &str, command: &mut Command) -> Result<(), String> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| format!("cannot run `{}`: {e}", command.get_program().to_string_lossy()))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("`{name}` failed:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// Every file in `folder` and in those inside it.
fn all_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(|e| format!("cannot read `{}`: {e}", folder.display()))?.flatten() {
        let path = entry.path();
        if path.is_dir() { found.extend(all_files(&path)?) } else { found.push(path) }
    }
    Ok(found)
}

/// Three numbers as one that grows with each version.
fn version_code(version: &str) -> Option<u32> {
    let mut code = 0;
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() > 3 {
        return None;
    }
    for (i, most) in [2099, 999, 999].into_iter().enumerate() {
        let part = parts.get(i).copied().unwrap_or("0");
        if part.is_empty() || part.len() > 4 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n: u32 = part.parse().ok().filter(|n| *n <= most)?;
        code = code * 1000 + n;
    }
    // Android wants more than 0.
    (code > 0).then_some(code)
}

fn is_id(text: &str) -> bool {
    let is_name = |n: &str| n.starts_with(|c: char| c.is_ascii_alphabetic()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    text.contains('.') && text.split('.').all(is_name)
}

/// The name of a file as a part of an id.
fn as_id(name: &str) -> String {
    let part = |c: char| match c {
        'a'..='z' | 'A'..='Z' | '0'..='9' => c.to_ascii_lowercase().to_string(),
        c if c.is_ascii() => "_".to_string(),
        c => format!("u{:x}", c as u32),
    };
    let id: String = name.chars().map(part).collect();
    if id.starts_with(|c: char| c.is_ascii_alphabetic()) { id } else { format!("a{id}") }
}

/// The bytes of `CLASSES`, which has what they are made from in its first line.
fn classes() -> Vec<u8> {
    let (mut out, mut bits, mut count) = (Vec::new(), 0u32, 0);
    for b in CLASSES.split_once('\n').map_or("", |c| c.1).bytes() {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        (bits, count) = (bits << 6 | u32::from(value), count + 6);
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        *t = (0..8).fold(i as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 });
    }
    !bytes.iter().fold(!0, |c, b| c >> 8 ^ table[(c as u8 ^ b) as usize])
}

/// A ZIP with `files`, none of them packed. A library starts at a multiple of 16 KB, the biggest pages of memory
/// that Android has, and any other file at one of 4 bytes.
fn package(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    fn put(out: &mut Vec<u8>, size: usize, values: &[usize]) {
        values.iter().for_each(|v| out.extend(&v.to_le_bytes()[..size]));
    }
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, bytes) in files {
        let start = out.len();
        let unit: usize = if name.ends_with(".so") { 16384 } else { 4 };
        // What makes the file start there has the number that Android's own tool for it uses.
        let before = start + 30 + name.len() + 6;
        let room = 6 + before.next_multiple_of(unit) - before;
        // The version of the format, no options, not packed, and the first day that a ZIP can say.
        let mut about = Vec::new();
        put(&mut about, 2, &[10, 0, 0, 0, 0x21]);
        put(&mut about, 4, &[crc32(bytes) as usize, bytes.len(), bytes.len()]);
        put(&mut about, 2, &[name.len()]);
        out.extend(b"PK\x03\x04");
        out.extend(&about);
        put(&mut out, 2, &[room]);
        out.extend(name.as_bytes());
        put(&mut out, 2, &[0xd935, room - 4, unit]);
        out.resize(out.len() + room - 6, 0);
        out.extend(bytes);
        list.extend(b"PK\x01\x02\x0a\0");
        list.extend(&about);
        put(&mut list, 2, &[0, 0, 0, 0]);
        put(&mut list, 4, &[0, start]);
        list.extend(name.as_bytes());
    }
    let start = out.len();
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    put(&mut out, 2, &[files.len(), files.len()]);
    put(&mut out, 4, &[list.len(), start]);
    put(&mut out, 2, &[0]);
    out
}

/// The tools that make a package.
pub struct Sdk {
    folder: String,
    aapt2: String,
    platform: String,
    apksigner: String,
    java: String,
}

/// The C compiler for one kind of processor.
pub fn compiler(ndk: &str, abi: &str) -> Result<Cc, String> {
    let mut cc = Cc::gnu(ndk).ok_or(format!("cannot run C compiler `{ndk}`"))?;
    cc.target = ABIS.iter().find(|a| a.0 == abi).map(|a| a.1);
    cc.stack = None;
    Ok(cc)
}

/// The value of a variable of the environment that is not empty.
fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn exe(path: &str) -> String {
    format!("{path}{}", std::env::consts::EXE_SUFFIX)
}

fn home() -> String {
    variable(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default()
}

/// The folder of the Android SDK.
fn sdk_folder() -> Result<String, String> {
    for name in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(folder) = variable(name) {
            return if Path::new(&folder).is_dir() { Ok(folder) } else { Err(format!("there is no folder `{folder}`, which `{name}` says is the Android SDK")) };
        }
    }
    let places = match std::env::consts::OS {
        "windows" => vec![format!("{}/Android/Sdk", variable("LOCALAPPDATA").unwrap_or_default())],
        "macos" => vec![format!("{}/Library/Android/sdk", home())],
        _ => vec![format!("{}/Android/Sdk", home()), "/usr/lib/android-sdk".to_string()],
    };
    let found = places.into_iter().find(|p| Path::new(p).is_dir());
    found.ok_or("there is no Android SDK here: Android Studio brings one, and `ANDROID_HOME` says where another one is".into())
}

/// Of the folders in `folder` whose names are `start` and a version, the newest one that has `file`. Gives the file.
fn newest(folder: &str, start: &str, least: u32, file: &str) -> Option<String> {
    let mut found: Vec<(Vec<u32>, String)> = Vec::new();
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Those for trying out have more in their names.
        let version: Option<Vec<u32>> = name.strip_prefix(start).and_then(|v| v.split('.').map(|n| n.parse().ok()).collect());
        let path = format!("{folder}/{name}/{file}");
        if let Some(v) = version.filter(|v| v[0] >= least && Path::new(&path).is_file()) {
            found.push((v, path));
        }
    }
    found.into_iter().max().map(|f| f.1)
}

/// The `clang` of the NDK.
fn find_ndk(sdk: Option<&str>) -> Option<String> {
    let system = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "darwin",
        _ => "linux",
    };
    let clang = exe(&format!("toolchains/llvm/prebuilt/{system}-x86_64/bin/clang"));
    match variable("ANDROID_NDK_HOME").or(variable("ANDROID_NDK_ROOT")) {
        Some(ndk) => Some(format!("{ndk}/{clang}")).filter(|c| Path::new(c).is_file()),
        None => newest(&format!("{}/ndk", sdk?), "", 0, &clang),
    }
}

/// A Java that runs: the one that is set, that of the system, or that of Android Studio.
fn find_java() -> Option<String> {
    let there = |path: String| Some(exe(&format!("{path}/bin/java"))).filter(|p| Path::new(p).is_file());
    if let Some(java) = variable("JAVA_HOME").and_then(there) {
        return Some(java);
    }
    // On macOS there is one that only says how to get Java.
    if Command::new("java").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
        return Some("java".into());
    }
    let places = match std::env::consts::OS {
        "windows" => vec![format!("{}/Android/Android Studio/jbr", variable("ProgramFiles").unwrap_or_default())],
        "macos" => vec!["/Applications/Android Studio.app/Contents/jbr/Contents/Home".to_string()],
        _ => vec![format!("{}/android-studio/jbr", home()), "/opt/android-studio/jbr".to_string(), "/snap/android-studio/current/jbr".to_string()],
    };
    places.into_iter().find_map(there)
}

/// The C compiler for Android and, for an app, the other tools. The error says all that is missing.
pub fn find_tools(app: bool) -> Result<(String, Option<Sdk>), String> {
    let folder = sdk_folder();
    let ndk = find_ndk(folder.as_deref().ok());
    if let (Some(ndk), false) = (&ndk, app) {
        return Ok((ndk.clone(), None));
    }
    let folder = folder?;
    let tools = |file: &str| newest(&format!("{folder}/build-tools"), "", 0, file);
    let (aapt2, apksigner) = (tools(&exe("aapt2")), tools("lib/apksigner.jar"));
    let platform = newest(&format!("{folder}/platforms"), "android-", PLATFORM, "android.jar");
    let java = if app { find_java() } else { None };
    if let (Some(ndk), Some(aapt2), Some(apksigner), Some(platform), Some(java)) = (&ndk, &aapt2, &apksigner, &platform, &java) {
        let sdk = Sdk { folder, aapt2: aapt2.clone(), platform: platform.clone(), apksigner: apksigner.clone(), java: java.clone() };
        return Ok((ndk.clone(), Some(sdk)));
    }
    let mut missing = String::new();
    let mut how = "\nAndroid Studio gets these in its settings, under `Android SDK`, and `sdkmanager` by their names.";
    if ndk.is_none() {
        missing += "\n  the C compiler: `ndk;27.3.13750724`, or a newer one";
    }
    if app && (aapt2.is_none() || apksigner.is_none()) {
        missing += "\n  the tools for packages: `build-tools;35.0.1`, or newer ones";
    }
    if app && platform.is_none() {
        missing += &format!("\n  a platform: `platforms;android-35`, or another one from {PLATFORM} on");
    }
    if missing.is_empty() {
        how = "";
    }
    if app && java.is_none() {
        missing += "\n  Java, which signs apps: Android Studio has one, and `JAVA_HOME` says where another one is";
    }
    Err(format!("the Android SDK in `{folder}` is not complete. What is missing:{missing}{how}"))
}

impl Sdk {
    /// The key for apps that are tried out, which the other tools of Android use too. It is made if there is none:
    /// a phone takes a new version of an app only with the key of the old one.
    fn key(&self) -> Result<String, String> {
        let folder = variable("ANDROID_USER_HOME").unwrap_or(format!("{}/.android", home()));
        let key = format!("{folder}/debug.keystore");
        if Path::new(&key).is_file() {
            return Ok(key);
        }
        std::fs::create_dir_all(&folder).map_err(|e| format!("cannot create `{folder}`: {e}"))?;
        let new = format!("{key}.{}", std::process::id());
        let keytool = match self.java.strip_suffix(&exe("java")) {
            Some(folder) => exe(&format!("{folder}keytool")),
            None => "keytool".to_string(),
        };
        let mut command = Command::new(keytool);
        command.args(["-genkeypair", "-keystore", &new, "-storepass", "android", "-keypass", "android", "-alias", "androiddebugkey"]);
        tool("keytool", command.args(["-keyalg", "RSA", "-keysize", "2048", "-validity", "10000", "-dname", "CN=Android Debug,O=Android,C=US"]))?;
        std::fs::rename(&new, &key).map_err(|e| format!("cannot write `{key}`: {e}"))?;
        Ok(key)
    }
}

/// For `cm doctor`: whether apps can be built here.
pub fn state() -> String {
    match find_tools(true) {
        Ok((_, sdk)) => format!("Apps for Android: the tools are complete, in `{}`", sdk.map_or(String::new(), |s| s.folder)),
        Err(why) => format!("Apps for Android: {why}"),
    }
}
