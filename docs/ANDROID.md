# Apps for Android

`android/apk.kv` makes an app that a phone installs (an APK) from a Kravo program and some web
pages. Nothing else is needed: no Android SDK, Gradle or Java. Kravo writes every file format
itself. Android's own tools only check the result, in `.github/workflows/android.yml`.

## Make one

```bash
bash scripts/build.sh                                                          # makes ./kravo
./kravo build android/apk.kv -o apk --allow-fs --allow-run                     # the tool
./apk key my-key.pem                                                           # once, for ever
./apk build android/example --key my-key.pem --kravo ./kravo -o pictures.apk
adb install pictures.apk                                                       # or open the file on the phone
```

`./kravo run --allow-fs --allow-run android/apk.kv -- build …` does the same without the second line.

| Option of `build` | What it does |
|---|---|
| `--key FILE`, `-o FILE` | The key to sign with, and the file to make |
| `--arch arm64`, `--arch x64` | Only for phones, or only for emulators on a PC. Without it, for both |
| `--debug` | The app can be looked into while it runs (`adb`, `chrome://inspect`). Not for others |
| `--kravo PATH` | The command that compiles the program. Without it, `kravo` from `PATH` |

**Keep the key, and keep it secret.** A phone takes a new version of an app only with the key of
the old one, and no one can make it again. Never commit it. Only you can read the file that `apk key`
makes. In GitHub Actions it belongs into a secret.

## What an app is made of

```text
kravo.toml        the name, the version and the part [android]
main.kv           the program
pages/index.html  the first page, with all other pages, pictures, styles and scripts beside it
```

```toml
name = "pictures"
version = "0.1.0"                 # 1.2.3 becomes Android's number 1002003; it must grow
entry = "main.kv"

[android]
id = "org.example.pictures"       # for ever: it is what makes two files the same app
title = "Pictures"                # under the icon
icon = "icon.png"                 # a square PNG, best 512 points wide. Without it, a K
icon_background = "#f2c14e"       # what stands behind the icon
background = "#faf7f0"            # of the window, before the page is there
background_dark = "#191a1c"       # the same when the phone is set to dark
pages = "pages"                   # "none": no web page, the program draws by itself
```

With `pages = "none"` the app has no WebView. Its screen is a surface of the graphics card: the
program hears of the size, of the bars that Android lays over its edges, and of the finger, and
answers with shapes to draw. The lines between
them are described at `Surface` in [android/host/host.kv](../android/host/host.kv);
[KGP](https://github.com/TearTyr/KGP) is the side of the program. A screen reader sees nothing
of such an app yet.

The program answers the questions of the page ([android/app.kv](../android/app.kv)):

```kravo
use "./kravo/android/app.kv"
app.serve(when(question): return {hello: question.name} end)
```

```html
<script src="/kravo.js"></script>
<script>kravo.ask({name: "Ana"}).then(answer => console.log(answer.hello))</script>
```

| In the page | What it does |
|---|---|
| `await kravo.ask(value)` | Gives the value to the program, and gives back what it returns. An error in the program is an error here |
| `await kravo.save(name, blob)` | Keeps a picture or a file. The page shows it as `/saved/NAME`, and the program finds it as `saved/NAME` |
| `await kravo.save_as(name, type, write)` | The user chooses where a new file goes outside of the app, such as the downloads. `write(add)` fills it with `await add(blob)`, as often as it likes. Gives `false` if no place was chosen |
| `kravo.remind(id, {title, words, hour, minute})` | A notification each day. Also `days: "0111110"` (from Sunday), `from: time`, or `at: time` for once |
| `kravo.forget(id)`, `kravo.reminders()` | Takes a reminder back; all that are set |
| `kravo.may_notify()` | Whether the user allows notifications |
| `kravo.opened_by()`, the event `reminder` on `window` | Which reminder opened the app |
| `<input type="file" accept="image/*" capture="environment">` | Opens the camera |
| `<input type="file" accept="image/*">` | Opens the phone's choice of pictures; without `accept`, of files. With `multiple`, more than one |

The program works in the app's own folder, which no other app can read. What it prints goes to
Android's log: `adb logcat -s kravo`. It has `--allow-fs` and nothing else. All questions are
answered one after the other.

## How it is made

| File | Does |
|---|---|
| `android/apk.kv`, `project.kv` | The command; reads `kravo.toml` |
| `android/manifest.kv` | What Android has to know: the screen, the permissions, the icon, the colors |
| `android/xml.kv`, `resources.kv` | Android's binary XML and `resources.arsc` |
| `android/host/host.kv`, `names.txt` | The part that Android starts, in Kravo; and the types of Android that it uses |
| `android/compile.kv`, `dex.kv` | Compile `host.kv` to `classes.dex`, which is what Android runs |
| `android/sign.kv` | The key, its certificate and the signature |
| `android/app.kv`, `android/host/kravo.js` | The program's side and the page's side |
| `android/pack.kv` | Puts `android/host/` into `hosttext.kv`, which the tool carries with it |
| `android/lib/` | Its tools: `bytes`, `crc32`, `sha1`, `hash` (SHA-256 and HMAC), `p256` (ECDSA), `der`, `zip` |
| `android/tests.kv`, `device.kv` | The tests, without and with a phone |

Android starts `kravo.Screen`, a screen with Android's own web view. The app's program is a usual
Kravo executable that lies in the app as `lib/arm64-v8a/libapp.so`. It is started as a process of
its own and speaks with the screen over its input and output, one line for each answer.

## What was chosen, and why

As of January 2027:

- **Made for Android 17 (API 37), runs from Android 8 (API 26).** 37 is the newest stable version, and
  Google Play asks for 36 at least. 26 is the first with channels for notifications and today's icons.
- **Signature v2 and v3, with ECDSA P-256 and SHA-256.** Android 8 reads v2, Android 9 and later v3. v3.1
  is only for changing the key. v3.2 of Android 17 adds a signature against quantum computers, is optional
  and needs v3 as well.
- **Programs for arm64 and x64, aligned to 16 KB,** as phones with large memory pages need it.
- **The program is a file of its own** (`extractNativeLibs`): Android lets an app start only what was
  installed with it, never what it wrote itself.
- **No sockets.** Input and output are enough, no other app can reach them, and the app needs no
  permission for the network. Pages cannot load anything from it either.
- **One address, if the app names it.** With `newest = "https://..."` in `[android]` the app gets the permission
  for the network, and the page can fetch that one file as `/newest.json`, to tell the user of a newer version.
  A link with `https://` opens in the browser, which downloads the new file; Android asks before it installs.
- **Sharing.** `kravo.share(name, blob)` opens Android's choice of apps and lets the chosen one read that one file.
- **Reminders may come late,** usually some minutes, and more when the phone saves power. An alarm to the
  minute needs a permission that the user must find in the settings, or that Google Play grants only to clocks.
- **Notifications are asked for with the first reminder** (Android 13 and later). Reminders are set again
  after a restart, an update, or a change of the clock.
- **Camera and pictures without a permission.** The camera app takes the picture and writes it into this
  app; the phone's own chooser gives the one picture that the user picks. The access is granted in plain
  words, since Android 18 no longer does it by itself.
- **Android may back up the app's folder** (`allowBackup`) if the user has that turned on, up to 25 MB,
  so that a new phone has the old data. An app with more than that is not backed up at all, so let the user
  write a copy with `kravo.save_as`.
- **Turn a canvas into a file in a worker** (`OffscreenCanvas.convertToBlob`). On the page itself Chrome waits for
  an idle moment with `toBlob` and with `convertToBlob`: 6.8 seconds after a touch, measured in Chrome without a window.
- **The page keeps clear of the bars, the camera hole and the keyboard:** since Android 15 an app draws to
  the edges of the screen, and since 16 it cannot refuse.
- **Going back** uses the way of Android 13 and later, which alone works for apps made for 36.
- **Android's web view** is kept up to date by the phone, so pages may use what today's Chrome can.

## To others' phones

Android now asks who made an app. It began in September 2026 in Brazil, Indonesia, Singapore and
Thailand, and the rest of the world follows from January 2027 on, step by step. An app of a maker
who is not registered can still be installed

- with `adb install`, as before;
- after the "advanced flow" in the phone's settings, which is done once and takes a day of waiting;
- on up to 50 phones with a free account for limited distribution, without showing an identity card.

A full account costs 25 dollars. Either account registers the app's `id` with its key, one more reason
to keep the key. See [developer.android.com/developer-verification](https://developer.android.com/developer-verification).

## What is checked, and what is not

- The hashes, the signature arithmetic, ZIP and DER: against the examples of their standards.
- The app: `aapt2`, `dexdump`, `apksigner` and `zipalign` of Android 17 read it without complaint, and every
  name in `names.txt` is compared with Android's list of its classes.
- On an emulator with Android 17: the page shows what the program says, a picture is there after a
  restart, the reminder comes as a notification and opens the app, the camera and the chooser open, and the
  reminder is set again after the phone was restarted.
- **Not checked: a real phone.** The arm64 program is the same that CI tests on arm64 Linux.
- **The arithmetic of the key is not hardened.** How long it takes depends on the key. It is for signing
  on your own machine, not for a server that signs for strangers.

## Limits

- One picture or file at a time. If Android ends the app while the camera is open, that picture is lost.
- All pages together have at most 256 MB, and one file 16 MB. Files in the app are not packed smaller.
- No app bundle (`.aab`), which Google Play asks for new apps. This is for installing directly.
