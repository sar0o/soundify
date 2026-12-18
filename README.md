<p align="center">
  <img src="docs/ekran/en-gece-home.jpg" width="900"
       alt="Soundify showing Spotify playlists and SoundCloud uploads in one library">
</p>

# Soundify

I had two music apps open all day. Spotify for everything that gets released properly,
SoundCloud for the remixes, DJ sets and fan uploads that never make it anywhere else. Soundify
is how I stopped doing that: both services land in one library and one queue, so a Spotify track
and a SoundCloud upload play back to back, with a crossfade in between.

It's a real desktop app written in Rust, not a web page in a window. It opens straight away and
sits at 30–40 MB of memory on Windows.

This repository is the source. Installers live in
[sar0o/soundify-releases](https://github.com/sar0o/soundify-releases/releases/latest).

## Install

On macOS (Apple Silicon):

```sh
brew install --cask sar0o/soundify/soundify
```

On Windows 10 or 11, grab `Soundify-Kurulum-<version>.exe` from the
[latest release](https://github.com/sar0o/soundify-releases/releases/latest) and run it. It
installs into your user folder and never asks for administrator rights.

Neither build is code-signed — that costs money I'd rather not spend yet — so the first launch
needs *Open Anyway* in System Settings on macOS, or *More info → Run anyway* past SmartScreen on
Windows. Installing through Homebrew skips that on the Mac.

You bring your own accounts. Spotify playback needs Premium, which is Spotify's rule, not mine;
SoundCloud is fine with a free account. Signing in to Spotify opens Spotify's own page in your
browser, so your password never touches the app.

## What it's actually like

The two services stop being two services. Your likes, playlists, albums, artists, radios and
podcasts from both sit in the same library, sorted together, searched together, queued together.
Soundify also registers itself as a Spotify Connect device, so Spotify on your phone can see it
and throw playback at it.

Lyrics were the part I spent the most time on. The sung word lights up and lifts while the lines
further away blur out, pulled from Spotify's own syllable timing, LRCLIB, NetEase or Genius —
whichever actually has the track. SoundCloud titles are a mess of decorated letters and
"artist - title (sped up)", so there's a pile of matching logic to make them line up anyway. For
uploads that have no lyrics anywhere, a separate build transcribes them from the audio.

Your own files are first-class. Point it at a folder and FLAC, ALAC, WAV and AIFF play
untouched, tags and embedded art read straight from the file. Spotify only hands lossless to its
own apps, so streams there stop at 320 kbps — if you want lossless, it comes from your drive.

The rest is the stuff I wanted for myself: listening statistics going back as far as your
imported Spotify history, an equalizer that remembers a different setting for your speakers and
your headphones, a command palette on ⌘K, rebindable shortcuts, themes you can edit as a plain
file, and small extensions you switch on one at a time — Discord status, Last.fm scrobbling, a
click-through lyrics strip over a game, a now-playing card for OBS. Interface in English or
Turkish.

More screenshots and a longer tour: **[soundify's site](https://sar0o.github.io/soundify-releases/)**

## Building it

```sh
cargo run --release
cargo test --lib
```

The interface tests open the real app headless, draw every page at three window sizes in two
scales and two themes, and look for text that overlaps. Packaging is
`./scripts/bundle-macos.sh` for the Mac app and `./scripts/package-windows.sh` for the Windows
installer, cross-compiled from macOS — that one wants `rustup target add x86_64-pc-windows-gnu`
and `brew install mingw-w64 makensis`.

Installers are built from this source and published to the releases repository with a
`SHA256SUMS.txt` and an Ed25519 signature over it. The app checks both before it installs an
update and refuses anything that doesn't verify; the signing key lives with whoever cuts the
release, never in the repository.

## License

GPL-3.0-or-later ([LICENSE](LICENSE)) — take it, change it, ship it, as long as what you ship
stays open under the same terms. Vendored code keeps its own license: `vendor/librespot-core`,
`vendor/librespot-connect` and `vendor/sysinfo` are MIT, `vendor/winit` Apache-2.0, `vendor/whisper-rs-sys` Unlicense.
Fonts sit under `assets/fonts` with their licenses next to them, and Settings → About lists all
of it inside the app.

Soundify is for personal use. Neither service blesses unofficial clients, and it never downloads
or stores audio.

Something broken? The log usually says why — `~/Library/Application Support/soundify/soundify.log`
on macOS, `%APPDATA%\soundify\soundify.log` on Windows. Paste the last few lines into an
[issue](../../issues).
