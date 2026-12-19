# Shipping your Usagi game to Android

This page is for **game makers**, not engine developers. It explains, in
everyday terms, how to turn your game into an app that runs on Android
phones and tablets — and what to do when something goes wrong. If you want
the deep technical story, see `DEVELOPING.md` (Android Build Notes).

---

## Contents

- [What you can do](#what-you-can-do)
- [What you need](#what-you-need)
- [Making the APK](#making-the-apk)
- [Putting it on a phone](#putting-it-on-a-phone)
- [Updating a game that's already installed](#updating-a-game-thats-already-installed)
- [Before you ship: things worth setting](#before-you-ship-things-worth-setting)
- [Publishing on Google Play](#publishing-on-google-play)
- [If something goes wrong](#if-something-goes-wrong)
- [The short version](#the-short-version)


## What you can do

One command turns your game into a single app file:

```
usagi export
```

That's it — the plain export builds **everything** at once: the Android app,
the desktop builds, the web build, and a portable game file. If all you want
is the Android app and nothing else, add `--target android`:

```
usagi export --target android
```

Either way, when it finishes you'll find a file ending in `.apk` (the plain
export puts it inside the `export/` folder). That file **is** your Android
game. Anyone can copy it to an Android phone and install it, the same way
you install any other app from outside the Play Store.

You don't need to install Android Studio, the Android SDK/NDK, Java, or any
other developer tooling. Usagi downloads a small prebuilt runtime package
the first time you export and reuses it afterwards. If that package isn't
available for your engine version yet, the desktop and web exports still
succeed — Usagi just skips Android with a note instead of failing.

## What you need

- A computer with Usagi installed.
- Internet access for the first export (the runtime download).
- For testing: an Android phone or tablet running **Android 9 or newer**
  (2018 and later). Low-memory "Go edition" phones are supported too.

## Making the APK

In the folder that holds your game (`main.lua`, sprites, sounds, and
`usagi.conf` if you have one):

```
usagi export
```

You'll find `<your-game>-android.apk` in the `export/` folder it creates
(or the exact file `--target android` names when you run the targeted
export).

Useful extras (all optional):

| What you want                                  | What to type |
| ---------------------------------------------- | ------------ |
| Name the output file yourself                  | `usagi export --target android --output my-game.apk` |
| Use a runtime package you already downloaded   | `usagi export --target android --template-path path/to/folder` |
| Build the LuaJIT flavor of the runtime         | `usagi export --target android --luajit` |
| Sign it with your own key (for the Play Store) | `usagi export --target android --android-keystore my-key.pem` |

## Putting it on a phone

1. Find the `.apk` file Usagi created.
2. Copy it to the phone — USB cable, Bluetooth, email to yourself, a chat
   app, a cloud drive, anything that moves a file.
3. On the phone, tap the file. Android will warn that the app comes from
   outside the Play Store. Choose **install anyway** (you may need to allow
   "install unknown apps" for the app you used to open it, e.g. your file
   manager — Android asks once and remembers).
4. Open the game from your app list like any other app.

Alternatively, put the `.apk` on a website or itch.io page and download it
directly on the phone — same install prompt, same result.

## Updating a game that's already installed

Export the new version and install the new `.apk` right over the old one.
The phone replaces the app and **keeps the player's save data** as long as
the version number is the same or higher. If you set a version number in
`usagi.conf` (`android_version_code`), make it go up with each release —
that number is what stores and phones use to decide "newer".

## Before you ship: things worth setting

Everything below goes in your game's `usagi.conf` file. All of it is
optional — a game with no `usagi.conf` exports fine with sensible defaults.

**Your app's name and version (for stores and updates):**

```
android_version_code = 1
android_version_name = "1.0"
```

`version_code` must go up with every release you publish. `version_name` is
the label players see.

**Screen orientation (so the game doesn't flip when the phone turns):**

```
screen_orientation = portrait    # or "landscape", or "sensor" (rotates freely)
```

**On-screen touch buttons** — this is the big one for phones. Games that
were designed for a keyboard can show the engine's built-in virtual buttons
on touch screens. Where the buttons appear is up to you:

```
show_touch_controls = android      # only in the Android app
show_touch_controls = web,android  # in the web build and the Android app
show_touch_controls = mobile       # android + web
show_touch_controls = detect       # hidden until someone actually touches the screen
show_touch_controls = never        # never (same as the old false)
show_touch_controls = always       # everywhere (same as the old true)
```

`detect` is the friendly default for games that run on both laptops and
phones: a touchscreen player gets buttons the moment they touch; a mouse
player never sees them. You can also combine values, e.g.
`show_touch_controls = android,detect` (always on in the Android app,
touch-activated everywhere else).

Which buttons appear is chosen separately, and each button uses a sprite you
draw:

```
touch_buttons = LEFT, RIGHT, BTN1, START
```

The engine looks for `sprites/touch_LEFT.png`, `sprites/touch_BTN1.png`, and
so on (add `sprites/touch_<NAME>.png` for every button you list). Button
size and see-throughness are adjustable with `touch_scale` and
`touch_opacity`. `touch_scale = 2`; per-button sprites live at
`sprites/touch_<ACTION>.png` (flat naming — no subdirectory).
Examples: See `examples/touch_overlay`

**Frame rate cap (native targets):**

```
max_fps = 60
```

## Publishing on Google Play

Sideloading needs nothing from you. Google Play needs your own signing key:

1. Make (or reuse) a release key. It's a small certificate file — any
   tutorial or tool that produces a PEM key works.
2. Export with it: `usagi export --target android --android-keystore my-key.pem`.
3. Upload the result to the Play Console. Keep the key and use the **same
   one for every update** — Android refuses an update signed by a different
   key.
4. Remember to raise `android_version_code` for each upload.

## If something goes wrong

**"The export command says it can't find an SDK / android.jar."**
Only the rare "build-from-source" export path needs the Android SDK. The
normal export is self-contained. If you *are* building from source, install
a compatible SDK platform once: `sdkmanager "platforms;android-34"` — very
new platforms (35/36) aren't readable by the exporter and are skipped
automatically when a usable one exists.

**"The app won't install."**
Check that the phone runs Android 9 or newer, that the file transferred
completely (the APK is a few megabytes — a partial download won't install),
and that "install unknown apps" is allowed for the app you opened it with.
If an older copy is installed with a *different* signature, uninstall it
first.

**"The app opens and immediately closes."**
Update to the latest Usagi and re-export. Current exports refuse to ship
packages that would have the launch-crash problem (the exporter audits
every runtime package before packing it). If it still happens, run this
from your computer with the phone plugged in and send us the output:

```
adb logcat -s usagi
```

That shows what the engine itself wanted to say. (Installing `adb` is a
one-time, two-minute job — search "adb platform tools".)

**"No sound / the screen looks stretched / buttons are tiny."**
Sound and display follow the platform's rules automatically. For button
size, set `touch_scale` (see above). For the overall look,
`resolution` in `usagi.conf` still controls the game's pixel grid, exactly
like on desktop and web.

**"Play Protect says this app is unknown."**
That's Android warning about apps outside the Play Store — normal for every
sideloaded game. Tap "install anyway". To avoid it for your players,
publish through Play (see above).

## GPU compute note

The engine's GPU surface (`gfx.compute_dispatch`, `gfx.gpu_points_draw`, the
GPU batch draws `gfx.gpu_pxs_draw` & friends with `gfx.gpu_sspr_draw`, and
image binding `gfx.image_bind` — see "GPU Compute", "GPU Batch Draws" and
"GPU Image Binding" in `README.md`) is desktop-only: Android's GLES2 driver
stack can't run it, and `gfx.gpu_caps().compute` reports `false` here. A
well-behaved game probes that flag and falls back to its CPU path, which is
what the bundled `examples/gpu/gpu_particles` and `examples/gpu/dandelion.lua` demos
do. Nothing else about Android games changes — the API exists, it just
refuses politely instead of computing.

## The short version

```
usagi export                     # make everything, Android app included
# export/my-game-android.apk is  # the app file
# copy it to the phone           # move it
# tap it, install anyway         # install it
# play                           # that's it
```

Tested on Android 14 and Android 13 (Go edition) devices.
