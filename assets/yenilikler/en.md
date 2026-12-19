# Soundify release notes. Each version starts with "## version"; items are "- [icon] Title: description".

## 0.5.14
- [duzelt] Shuffle plays every song: when playing through Spotify Connect, the app only checked whether its next song was somewhere in the batch handed to Connect, not whether it was the one Connect would play next. Once the order changed (turning shuffle on or off mid-song, searching and shuffling a list), Connect kept its old order and the songs in between were skipped. Handing playback to another device no longer shuffles the already-shuffled order a second time.

## 0.5.13
- [duzelt] All your likes really show up now: with a large library most liked songs were never loaded. Their details were requested one song at a time and Spotify stopped answering after a few hundred, so in a library of 6,000+ likes only ~300 had a title; the rest never appeared in searches (only some of an artist's songs showed up). Details now come in batches of 200 per request, and every like loads.
- [sayfa] The artist page keeps its discography: on Windows the memory saver deleted the page you were looking at every few seconds and never asked for it again, so the discography vanished and only your liked songs were left. The open page is now always kept.

## 0.5.12
- [duzelt] Searching Liked Songs finds everything: searching for a song or artist in Liked Songs showed only some of the matches, because only the first ~400 likes were fully loaded. All your likes are loaded now, featured artists count too, and "ş" and "s" are no longer the same letter: "şam" finds only Şam, while "sam" finds both.
- [soz] Search by lyrics: type a line from a song (three words or more) in search and the song shows up, from your own library first.
- [duzelt] Better search results: songs by the artist you typed come first, then the ones you liked or saved in playlists; unrelated results are filtered out.
- [sayfa] Artist pages open instantly: when Spotify was busy, artist pages took a while and sometimes showed only the name. Pages you have opened before now appear right away and refresh in the background; an incomplete page is retried automatically.
- [telefon] Spotify Connect plays the song you picked: choosing a song from search or Liked Songs on your phone sometimes played a different, random song. Now exactly the song you tapped plays.
- [hiz] Games keep their frame rate: starting a song while gaming no longer drops the game's FPS. Soundify lowers its own priority while a game is open (the sound itself never stutters) and postpones heavy work like syncing lyrics until you're back.

## 0.5.11
- [hiz] At most ~35 MB while you game: on Windows, with a game like League of Legends open, Soundify's memory could still climb to ~100 MB. The app only released memory while drawing a frame, and during a game it hardly draws any, so the growth in between went unnoticed. Now a separate watcher runs independently of the window: when Soundify is in the background or under a game and goes above ~35 MB, memory is released within a few seconds. The target while in front is also below 40 MB now.
- [gorunum] Title with a collapsed sidebar: when the sidebar was collapsed, "SOUNDIFY" spilled over the edge between the sidebar and the page and sat across two colours. Now the logo slides to the centre of the narrow sidebar and the text fades out softly when it doesn't fit.

## 0.5.10
- [hiz] Memory stays low while you game: on Windows, Soundify sitting under a full-screen game (like League of Legends) redrew the whole page once a second, so the memory it had released climbed back to ~100 MB during the game. Now nothing is drawn while it's hidden, memory is released as soon as the game opens and again often while it runs, and more often when a game is open on another screen.
- [hiz] Less memory: lower memory targets on macOS and Linux; when the window is in the background, covers you can't see are dropped and free memory goes back to the system. On Linux memory is now measured the way the system monitor shows it.
- [soz] Lyrics with depth: on the lyrics page the current line is full size and sharp; other lines are a little smaller and fall out of focus the further away they are. When the line changes, the new one grows into focus and the word being sung lifts and glows. Scroll by hand and every line is sharp.
- [soz] New lyric card in the big player: when the line changes, the old one slides up, shrinks and fades out of focus; the new one comes in row by row from below with a gentle spring, sharpening as it lands. The sung word glows. The lyric line in Chill and the mini players works the same way.
- [sihir] The fluid background keeps flowing when paused: it no longer freezes when the song stops, it just flows slower and speeds up smoothly when you play. The blocky "pixel" squares in its sheen are gone and the pattern stays smooth when scaled up.
- [gorunum] Windows title bar: no longer a separate black strip; the page colour and the sidebar reach all the way to the top. "SOUNDIFY" uses the same type as the app's section labels and dims softly when the window is in the background.
- [gorunum] Smoother cover colour in the player bar: when the song changes, the glow on the left flows to the new cover's colour in one continuous move, with no detour through grey and no stepped colour jumps.

## 0.5.9
- [duzelt] Queueing the same song twice no longer stalls playback: adding a Spotify song twice with "Play next" left the second copy stuck "loading" on the Connect player, with no sound and no way to skip. The same track back to back now plays on the local player.
- [duzelt] Stalled playback recovers on its own: if the app looks like it is playing but no audio flows (the output dropped, a player got stuck), it notices within seconds, reopens the audio output and reloads the track where it was. No restart needed.
- [hiz] The next song is ready in advance: a song added with "Play next" or "Add to queue" starts preloading right away, so the switch doesn't wait.
- [gorunum] Smoother loading ring: the ring on the play button grows and shrinks with a fading tail and fades in and out softly; it no longer flashes when a song starts quickly.
- [gorunum] A more natural hype ring: strong beats send soft ripples out of the play button; a new beat no longer cuts off the last one, they flow over each other.
- [gorunum] Traffic lights centred on the collapsed sidebar: on macOS the three buttons sit right in the middle of the narrow column; in Chill the logo lines up with the content card.
- [gorunum] White logo in light themes: Chill's logo is a white tile with a dark mark on light backgrounds.
- [gorunum] Lime icon in the Lime theme: with Lime selected, the Dock icon switches to the green icon from the website.
- [duzelt] The see-through square in the big player's corner is gone: in Chill the player card's colour clouds no longer spill past its rounded corner.

## 0.5.8
- [duzelt] Dial covers show up: the narrow dial plates on the home page stayed pitch black with dark covers; the station's first covers now sit at the bottom of each plate.
- [gorunum] Chill greeting in the cover's colour: the banner at the top of the home page takes the playing cover's own colour instead of a muddy purple on dark covers.

## 0.5.7
- [gorunum] Lime is green on the home page too: the glow at the top of the home page follows the theme's green instead of the playing cover in Lime, so it no longer looks like Night at first glance.

## 0.5.6
- [guncelle] Linux: Soundify now runs on Linux. The AppImage opens without installing and updates itself; there is also a .deb package for Debian, Ubuntu and Mint.
- [gorunum] Lime theme: the site's green palette in the app. Green-tinted surfaces, lime icons and selected menu, a gradient play button; clearly different from Night now.
- [sihir] The fluid backdrop is back: a silky flow from the cover's three colours that gently breathes with the music. It also runs on the Light profile.
- [ses] Instrument effects in Hype mode: a melody beam, a bass floor glow, a vocal halo, hi-hat sparkles and a closing light at the end of the song. Intensity setting: Calm, Normal, Intense.
- [soz] Timing lyrics by hand, rebuilt: your reaction time and the audio delay are subtracted for you; when you finish, the song plays again, you can shift every line earlier or later together, and undo the last tap.
- [soz] The lyrics card no longer cuts lines: in the big player a line that doesn't fit shrinks or wraps onto two lines, and the fill follows word timings.
- [hiz] Search a list and play: with a search in a playlist or album, play and shuffle play only the matching tracks, and Enter plays them too. Search ignores accents: "beyonce" finds Beyoncé.
- [sihir] Local music: drop a music folder or file onto the window to add it to your library. The library has an Add folder button.
- [gorunum] Chill Vibes: play buttons are black; switch them to the accent colour in Settings → Chill Vibes. New Soundify accent, the real Soundify mark at the top left, one accent everywhere.
- [sihir] The Hextech mini player is redrawn; the Classic mini shows a hype glow in the cover's colour along its edges and a lyrics line at small sizes.
- [duzelt] Fixes: rows no longer vanish when you search a list and scroll; the top result card and type pill don't overflow; names in the track credits list don't overlap; hand timing fits on phones.

## 0.5.5
- [baslangic] Soundify when the computer starts: Settings → Startup. The app comes up on its own when you log in; with "Start quietly" it waits in the background with no window (open it from the notification area on Windows, the Dock on macOS).
- [devam] Pick up where you left off: On startup the last track resumes from the second it stopped. It waits for the account to connect, and quietly gives up if it never does.
- [sayfa] Start page: Choose the page Soundify opens on — home, library, liked songs, recently played, browse or now playing.
- [uyku] Keep the computer awake while playing: The system will not sleep while music is on; the display still dims, and the lock is released as soon as playback stops.

## 0.5.4
- [gorunum] Chill Vibes gets its own player bar: the volume slider is always open to the right of the volume icon, next to new lyrics and queue buttons. The cover gently breathes with the music and shows a small equalizer; the play button's glow swells with the sound and rings out on strong beats; the progress bar flows from the cover's colour into black with a glowing tip. When the song changes the title slides in, and long titles scroll on hover.
- [sihir] Chill big player: a bright, pastel listening room with a big cover, a live lyrics card (or what's next), grey square action buttons and a gradient play button. On the lyrics, credits and comments tabs the room fades into the cover's dark colour.
- [ayar] Chill menus and settings: three-dot menus are white cards with large corners, and their icon tiles fill with the accent colour on hover. In Settings the selected category's card slides between rows and switches use the accent gradient. Stats opens with a cover collage banner.
- [gorunum] Personalize Chill: Settings → Appearance → Chill Vibes (or the three-dot menu at the top). Six accent colours (one from the playing cover), window background, banner with cover photo/blur/colour, artists or up next in the right column, corner roundness, compact table, lively player and cover glow. "Back to the reference" resets everything.
- [duzelt] Hype mode truly in time with the sound: the device's own output latency is now read from macOS — with Bluetooth headphones the effects ran 150–250 ms early. The cover and the light now peak on the same frame as the beat and the drum wave starts straight from the beat (on built-in speakers they lagged about 100 ms). Slow drift over long sessions and a false beat on song change are fixed too.

## 0.5.3
- [duzelt] Hype mode now moves with the sound: the effects used to run ahead of it. Soundify now measures how much audio is still queued in the sound card and delays the visuals by exactly that much — buffer depth differs from device to device, which is why it sometimes looked right and sometimes did not. For delays the app cannot see (Bluetooth headphones), Settings → Appearance has "Hype delay".
- [sihir] Track intros: for uploads whose first minute is left silent to dodge copyright, the track menu has "Skip the intro" → "Start from here". That track then always starts from that point. Everything you marked is listed under Settings → Playback → "Track intros".
- [duzelt] The What's new card scrolls with the mouse wheel: the card was not registered in egui's area book, so the wheel never reached it, and the scrollbar only appeared when the pointer was exactly on it. It now fades in and out. Dialogs had the same problem.
- [duzelt] A playlist is no longer listed twice: Spotify's root list can count one playlist in two folders, and the SoundCloud library can return the same list as both yours and liked. The second copy could not be deleted from the service, so it stayed in the list.
- [duzelt] Misaligned rows in Settings: the custom colour picker under Accent colour and the "My games" box under Performance pulled the layout cursor back and let the next row overlap them. The custom colour is now the same round swatch as the presets. "Licences and thanks" is drawn as a continuation of the card instead of a square box dropped between rows.
- [gorunum] A new backdrop — Dunes: an evening sky, a sun on the horizon and overlapping sand ridges in the big player, coloured from the cover art. Aurora, Stars and Waves are gone (an old choice switches to Dunes by itself); dropping the two photos also made the download smaller.

## 0.5.2
- [sihir] Chill Vibes matches the reference: The window layout uses the reference's measurements. There is a white top bar with square buttons and a sliding tab pill, cover-art "Recent" on the left, a gray card in the middle, "Top artists" and a pink "Today" card on the right, and a gray player at the bottom. Column positions match too.
- [sihir] The cover behind the title: Open a playlist and its cover photo sits sharp right next to the huge title; its edges melt into the blurred cover and its left into a pink haze behind the title. The photo moves with the title's length. Albums and artists work the same way.
- [sihir] Transitions: Moving between playlists crossfades the old cover into the new one, the title rises in, then the table fades in. Scrolling the table collapses the banner into a slim strip with parallax, and the column headers stick below it.
- [ses] Colors from the playing song: The window's pastel clouds, the player glow and the bottom card take their color from the playing cover and drift when the song changes.
- [duzelt] A clean banner like the reference: only the three dots and pin remain. Shuffle, change cover and search in playlist are in the three-dot menu; search (⌘F) and sort appear to the right of the column headers. In the player, the volume slider opens when you hover the volume icon.

## 0.5.0
- [sihir] Chill Vibes is now its own app: When selected, every page is drawn in its own way. Playlists open like the reference, with an edge-to-edge banner (huge title, glowing play button) and a frosted table; albums and artists show the cover or portrait on the left of the banner.
- [sihir] New Chill screens: Home opens with a greeting banner (how long you listened today, the playing song on the right) and shortcuts to Browse, Radio, Podcasts, Made for you and New releases. Library, Albums, Artists, Discography, Search, Radio, Podcasts and Queue come with cover-collage headers.
- [ses] Listening room: In Chill, Now Playing merges the content card with the right column. The stage (backdrops, hype, lyrics, comments) is on the left and "Up next" on the right; double-click jumps to that track.
- [istatistik] The right column follows the page: the artists that appear most in a playlist, the artist's other releases on an album, similar artists on an artist page.
- [duzelt] The Chill banner header was missing shuffle, save, radio, follow and change-cover buttons; they are all back.

## 0.4.2
- [hiz] Lower memory on Windows again: 0.3.7 cut back memory trimming too far to avoid stutter, which pushed the number in Task Manager up. Soundify now trims every 30 seconds while in the background or hidden, and in the foreground when it is over budget and you haven't touched the mouse or keyboard for 3 seconds, so scrolling stays smooth.
- [sihir] Dial: Stations built from your own listening history at the top of Home: "3 years ago" and what you discovered this time of year, unreleased uploads, remixes, your most played. Tap a record to start a station; no network or service connection needed.

## 0.4.1
- [sihir] Shortcut card: Press "?" to see every shortcut, including the ones you changed, on one card.
- [ses] Per-device equalizer: Keep a separate equalizer for speakers and headphones; switching output brings that device's setting automatically (Settings → Equalizer → "Remember per device").
- [duzelt] Clearing the queue can be undone: the "Queue cleared" notification has "Undo", which brings the tracks back in their old order.

## 0.4.0
- [sihir] Extensions: Each one turns on with a single switch in Settings → Extensions. Ones that are off don't run at all and cost no memory or frame time.
- [sihir] Command palette (⌘K): Actions, pages, settings sections, lists and themes in one box, filtered as you type (accent-insensitive). With no match, "Search: …" opens the full search.
- [sihir] Discord status: "Listening to: song — artist", the cover, elapsed time and an "Open in Spotify" button show on your Discord profile. Hidden while paused and in a private session.
- [istatistik] Last.fm: Scrobbles what you play (Spotify, SoundCloud and local) and shows "now playing". Offline plays wait in a queue and are sent later; nothing is sent in a private session.
- [ses] System notifications: A notification when the track changes; by default only while Soundify is in the background.
- [soz] Desktop lyrics window: A small lyrics strip on top of everything, with the sung part lighting up. With "Click-through" on it ignores the mouse over a game; ⌃⌥Y shows or hides it.
- [hiz] Global shortcuts: Even when Soundify isn't in front (in a game, in a browser): ⌃⌥Space play/pause, ⌃⌥→/← next/previous, ⌃⌥↑/↓ volume, ⌃⌥L like.
- [sihir] Streamer card (OBS): A transparent "now playing" card to add to OBS as a "Browser source" (http://127.0.0.1:47333/simdi). Only reachable from this computer.

## 0.3.9
- [sihir] New theme: Chill Vibes. Pick it in Settings → Appearance. It has frosted white cards on a peach-to-lilac gradient, a purple-blue accent and a black play button.
- [sihir] Tabs on top: In Chill Vibes, navigation sits in the top bar (Home / Playlists / Albums / Artists), next to a wide search box, a new-releases bell and the settings menu.
- [sihir] Sidebar with covers: "Recent" shows your lists with big covers, the track count on each cover and a speaker on the playing one. Double-click a list to play it.
- [sihir] Banner list header: Playlists and albums open with a wide banner from the cover, with a big title, a glowing gradient play button on the right, and the three dots and a pin below.
- [istatistik] Listening card on the right: Shows your top artists and how long you listened today; one click takes you to your stats.
- [ses] Full-width player: A frosted strip at the bottom, with a long progress bar right next to the controls.

## 0.3.8
- [sihir] Theme foundation: Settings → Appearance shows themes as cards with small previews: Automatic (Night when the system is dark, Day when it's light), Night, Day and your own themes.
- [sihir] Make your own theme: "Copy this theme" writes every color of the current theme to an editable file. Change the colors, save, and Soundify applies them right away. The file can also set a window gradient, corner roundness, density and navigation style.
- [sihir] Accent color: The color of the play button, progress bar and selected items can now be chosen. It can be the theme's, one of 8 ready colors, your own color, or "From cover" (the playing song's cover).
- [sihir] Density: With "Compact", track rows are shorter and more songs fit on screen.
- [sihir] Home shelves: Which shelves show on Home, and their order, can be changed in Settings → Appearance.
- [sihir] Change shortcuts: Every action in Settings → Shortcuts has a "Change" button, and the next key you press becomes its shortcut. If that key belonged to another action, it's taken from there and you're told; "Back to default" restores it.
- [ses] Volume step: Choose how much the volume shortcuts change per press (5% / 10% / 20%).
- [guncelle] Move settings: Appearance, shortcuts, theme files and preferences can be exported to one file and imported on another computer. Accounts and history aren't included.

## 0.3.7
- [hiz] Lighter while gaming: While music played, the small "playing" bars redrew the whole window at the screen's refresh rate (144/240 Hz). Now they run at 30 fps, Soundify draws at most 60 fps in front and 30 fps behind other windows.
- [hiz] Better game detection: A fullscreen Unity/Unreal game covering Soundify's screen is now recognised (Soundify barely draws). Windows' own "fullscreen game running" state is used too, and Valve, GLFW/Minecraft, Riot and GameMaker windows are recognised. In the background Soundify switches to Windows efficiency mode (EcoQoS).
- [sihir] New performance settings: Settings → Performance has "Frame rate" (30 / 60 / screen rate), "Game mode" (automatic / always / off), a "My games" list for undetected windowed games, and a live "Frame meter" in the corner.
- [hiz] Fewer stutters: Filtering and sorting long lists no longer re-run every frame. Settings are no longer read from the database every frame. Sidebar lists are no longer copied every frame. The queue page only draws visible rows.
- [hiz] Images don't freeze a frame: The vinyl and sky photos decode in the background. Covers are spread over frames during fast scrolling.
- [hiz] Easier on the GPU: The fluid backdrop renders at half resolution (looks the same, a quarter of the cost). The player's glass blur refreshes 10 times a second while the window is in the background.
- [duzelt] Windows memory trim stutter fixed: Freeing memory every 30 seconds caused short freezes. Memory is no longer freed while Soundify is in front, and at most every 2 minutes in the background.
- [istatistik] Frame stats in the log: Every 5 minutes a "kare:" line goes to `soundify.log` (frames per second, stutter count, longest frame and what was slow). If a game stutters, send these lines.

## 0.3.6
- [ses] Hype locks onto the song: Effects follow a beat grid built from the tempo instead of each detected beat. A missed or late beat no longer makes the stage twitch.
- [sihir] Every instrument its own effect: The drum sends a wave out from the cover, the snare sweeps light across the stage, hi-hats make the dust sparkle. Only the drum pushes the cover.
- [ses] Stage colour from the song's key: Twelve notes are read from the audio; the dominant note sets the light's colour, and the stage turns as the chord changes.
- [soz] In step with the words: With word-timed lyrics, every sung word gives a small touch.
- [hiz] The track's character: Lights hurry on a driving, fast track and drift on a calm one, and the colour temperature settles to match.

## 0.3.5
- [sihir] Sorting rebuilt: "Sort" now shows what is picked ("Artist · Z → A") and lights up green while active. The panel explains each option and the direction has its own switch (it used to flip only when you picked the same option again). New options: most played and recently played. Sorting is human: numbers in natural order (2 before 10), Turkish letters in place, a leading "The" and punctuation ignored, tracks without an album last. "List order" tells you how the list can be dragged, and your dragged order can be reset there. Phones now get "Sort" at the top of lists too.
- [hiz] Lyrics-from-audio is a separate build: Soundify now ships without it; its settings, lyrics-page buttons and background listening are gone. If you want it, pick the "SestenSoz" file when downloading from GitHub (Windows: Soundify-SestenSoz-Windows, Mac: Soundify-SestenSoz-Mac). Switching to the plain build deletes the old add-on's files (hundreds of MB of model) from disk.
- [hiz] Less memory on Windows: Since 0.2.11 the Windows build has been made with a different compiler, and the memory allocator held on to too much memory there; Windows now uses the system allocator. The memory target on Windows is lower (Balanced 70 MB), and Soundify hands unused memory back to the system while another window is in front.

## 0.3.4
- [sihir] Local track studio: Local files now have "Edit" in the row menu: change the title, artist, album and pick a cover. Nothing is written to the file; changes show in Soundify and survive rescans.
- [soz] Paste lyrics: Any track whose lyrics exist nowhere (or come up wrong) can now get hand-pasted lyrics via "Edit lyrics" in the lyrics menu. Pasted lyrics take precedence over every source, and manual timing / audio alignment work with them too.
- [soz] Lyrics are persistent now: Found lyrics are stored on the device; reopening the same song loads them without the network (offline too).
- [soz] Lyrics inside the file: Embedded lyrics tags (USLT) in local files are read automatically.
- [soz] Lyrics-from-audio for local files: The add-on can now listen to and transcribe local files as well (same flow as SoundCloud).
- [sihir] Tidier Windows: The window has its own drop shadow (it used to sit flat like a card) and text on low-DPI screens is more readable with a half-point boost.

## 0.3.3
- [sihir] Library sorts by last played: The library and sidebar now put the list you played most recently on top (the default; alphabetical/track count/added order still available, pinned lists stay first).
- [sihir] Sort choice is remembered per list: The sorting you pick in a list (title, artist, duration…) is no longer forgotten when you leave the page.
- [sihir] Real reordering in your own Spotify playlists: Drag a row and the new order is written to your Spotify account (your phone shows the same order).
- [sihir] Custom order everywhere: Liked songs, SoundCloud/other people's playlists and albums can be reordered by dragging too; this order lives only in Soundify and can be reset from the sort menu.
- [duzelt] A failed search no longer shows up as "no results"; it shows its own message with a retry.
- [duzelt] The licence list is now in English in the English UI.

## 0.3.2
- [sihir] Hype mode hears the music: Effects no longer run on beats alone. The sound is split into 30 bands: the kick drives the edge darkening, hi-hats drive the dust; the song's brightness picks the light's colour (bass-heavy songs run warm, bright songs run cool); the drifting lights lock to the song's tempo; snare/effect entrances add short flashes.
- [sihir] Hype follows the lyrics too: A warm hit lands when a line starts, the light warms while vocals run, and the stage settles during instrumental bridges, opening back up at the chorus (on tracks with timed lyrics).
- [sihir] Artist scenes listen as well: Carti's film grain and scratches thicken with the hi-hats and the projector warms on vocals; Thug's bokeh rises with the tempo and glows on vocals.
- [sihir] Animations feel natural: Every open/close transition (hover, menus, panels) moved from a mechanical linear curve to a smooth one; the play button rings softly on click and pulses on strong beats while playing.

## 0.3.1
- [hiz] Lyrics-from-audio waits while you game: The add-on used to start listening the moment a SoundCloud track finished downloading, eating CPU and hundreds of MB of memory mid-game. It now waits while the window is in the background or a fullscreen game is up, and resumes when Soundify comes to the front (can be turned off in Settings → Lyrics). On Windows the listening process is also pushed onto efficiency cores.
- [hiz] One copy of SoundCloud audio in memory: Since 0.2.11 a downloaded track was kept in memory twice (5-10 MB per song, tens of MB for long mixes); now it's one.
- [hiz] Memory is logged: Usage is written to `soundify.log` every five minutes, so real usage during a game can be checked there.
- [hiz] Windowed games are detected too: Unity/Unreal/Source-based games slow Soundify down even when they're not fullscreen.
- [ses] The record is new: the old low-res, pixelated photo is replaced by a clean 2048 px render with a light star and micro-grooves (sharp on big screens); shuffle no longer plays the same artist back to back.

## 0.3.0
- [hiz] Smooth lyrics: Lyrics no longer stutter while flowing and scrolling. The "Light" memory profile animates at 60 instead of 30 fps, and an unfocused window (lyrics on a side screen) runs at 60 fps too. Gaming protection is unchanged: with a fullscreen game the frame rate still drops.
- [hiz] Less memory in the background: On Windows, when the window hides in the notification area or sits under a fullscreen game, artwork is released and freed memory goes back to the system, leaving the RAM to your game.
- [sihir] Hype mode, renewed: Instead of spinning beams, soft colours drift across the stage like concert lights; on a beat the cover springs forward and settles, a misty wave spreads from it, bass deepens the edges and dust rises like warm air.
- [ses] New vinyl look: Like SoundCloud, the cover is the record sleeve; the record peeks out to the right and spins, sliding out a little more when playback starts.
- [soz] Centred lyric times: The time shown at the left when hovering a lyric line is now centred in its gap.
- [istatistik] Spotify history coverage: The imported history card shows the date range it covers; if the package only spans the last year, a link to request the extended history appears.

## 0.2.13
- [telefon] Taps work again on the phone: Once a page was scrolled a little, every tap was mistaken for scrolling and swallowed; playing, skipping, seeking and buttons in playlists did nothing.
- [telefon] More natural touch feedback: Rows and cards show the pressed state after a short iOS-like delay and no longer flash under a finger that starts scrolling.
- [hiz] No FPS drop while gaming: With a fullscreen game in front, Soundify treats itself as hidden and draws once a second; in the background the frame cap now also covers egui animations and the UI thread yields to the game.
- [sihir] Close to the notification area: With "Keep playing when closed" on, the window disappears entirely (not in the taskbar or Alt+Tab) and music keeps going; open, play/pause, skip or quit from the tray icon.
- [duzelt] Media keys while minimized: The system "Now playing" info and media keys stay up to date while the window is minimized or hidden.
- [sihir] New title bar: The app's own logo and a more readable font at the top left on Windows.

## 0.2.12
- [sihir] Search inside lists: Liked Songs and albums now have a filter box; ⌘F (Ctrl+F on Windows) searches the open list, ⇧⌘F or / opens global search.
- [sihir] Middle-click scrolling: Like in a browser, press the middle mouse button and move up or down; the list flows that way. Hold and drag to scroll until you let go.
- [hiz] Keyboard navigation: Home/End jump to the top and bottom of a list, Page Up/Page Down scroll a screen.
- [duzelt] Artist pages don't get stuck: A request that never answers no longer waits forever; after 25 s you get "try again". Spotify's busy (429) responses are retried automatically.
- [duzelt] The right icons: Every sort option has its own icon; mixed-up icons in the backdrop, hide/show and queue menus are fixed.

## 0.2.11
- [duzelt] Seeking fixed: Clicking the progress bar restarted the song. Seeking a downloaded SoundCloud track now starts from the right segment, and a seek that doesn't take is retried once.
- [istatistik] How ranks moved: Track, album and artist lists show ▲/▼ and NEW versus the previous period.
- [istatistik] Highlights and fingerprint: Listening milestones, your biggest find, artists you came back to, one-song crushes; a five-measure listening fingerprint radar.
- [istatistik] Artist race: In the year view, the monthly rank of your top five artists.
- [ses] A more detailed equalizer: Live spectrum of what's playing, stereo width, headphone crossfeed, save your own presets.
- [ses] Seek step: Choose how far the keyboard and media keys skip (5–30 s).
- [telefon] Scrolling no longer plays songs on the phone: Scroll touches in lists aren't taps anymore; the search box opens on tap and playback comes back after an audio interruption.

## 0.2.10
- [duzelt] Controls always respond: Seeking, next/previous and shuffle play sometimes did nothing; a stale Spotify "playing on another device" report was sending them to that device. If Connect doesn't respond, the song now plays on this device.
- [hiz] No FPS drop while gaming: In the background Soundify draws at most 20 times a second (once a second when minimized), leaving the graphics card to the game.
- [soz] Untimed lyrics can be timed: From the sync menu, "Time manually" (tap lines along with the song) or, on SoundCloud, "Time from audio". The timing is saved; fine-tune by clicking a line.
- [guncelle] Lyrics from audio on Windows: The add-on now installs on Windows too; it runs on the CPU at low priority without a console window.
- [hiz] Faster transcription: Writing with the large model takes about a third less time; skipping a song no longer shows a "couldn't decode" error.

## 0.2.9
- [hiz] Smooth while writing lyrics from audio: Transcription now runs at background priority, so the frame rate holds while it works.
- [telefon] Spotify connects on iPhone: The session used to be refused every time; it opens now. If it can't connect, Settings → Accounts has Log out so you can start over.
- [duzelt] No more endless loading: With Spotify or SoundCloud not connected, podcasts, credits, comments and artist tabs no longer spin forever; they say why.
- [duzelt] A solid queue: Songs you remove from the queue no longer come back after shuffling or restarting the app.
- [ses] Keeps going at the end: Pressing Next on the last song lets autoplay continue with similar songs.

## 0.2.8
- [hiz] Always the desktop layout on a computer: Narrowing the window no longer drops you into the phone layout.
- [guncelle] Our own title bar on Windows: Logo and name on the left, window buttons on the right; the app now sits like a system window.
- [ses] Hype follows the song: The light breathes with the bass, every beat sends a wave out from the cover, and stage beams turn behind it.
- [sihir] Livelier browsing: Play buttons on cards and the shelf arrows fade in and out, cards lift on hover, link underlines open up.
- [duzelt] Cache meter in its place: In Settings → Storage the usage bar moved from the corner of the row to under the usage text.

## 0.2.7
- [soz] Lyrics from audio: SoundCloud tracks are listened to; missing lyrics are written, found lyrics are fitted to the words heard, and lyrics for another song are fixed. Optional add-on: Settings → Lyrics from audio.
- [hiz] Light and accurate: The recommended model is 195 MB, ~400 MB memory while listening, and beats the large model at line syncing. A large model (575 MB) can be added for better transcription of leaks.
- [duzelt] Seeking fixed: On SoundCloud the progress bar and lyrics no longer jump back to the start; seeking works instantly even while downloading.
- [sihir] The right artist: Fan-account uploads are credited to the real artist; tracks found on Spotify get the artist and lyrics from there.

## 0.2.6
- [istatistik] Much more detailed stats: Your habits (listen per track, skips, sessions, longest session, late-night and weekend share), variety and repeat champion, a day × hour weekly rhythm.
- [sihir] Filter everything: Filter stats by artist; search and sort the full ranking and a list of every single play, or show only skips.
- [duzelt] Sturdier SoundCloud: No more "session closed" warnings while playing; temporary errors are retried automatically.
- [telefon] Stats on your phone: A phone-friendly layout; pick your Spotify history from Files with a tap (zip works too).
- [kilit] Like from the lock screen: Add the playing track to your likes right from the lock screen.
- [hiz] Scrolling top bar: The top bar gains a backdrop as the page scrolls; on phones the large title shrinks.

## 0.2.5
- [soz] Lyrics from audio: SoundCloud tracks without lyrics get them transcribed and synced from the audio (optional add-on).
- [telefon] Spotify sign-in fixed on iPhone: Sign-in opens in Apple's secure sign-in window.
- [guncelle] New Windows installer: A dark, Soundify-styled setup screen.

## 0.2.4
- [telefon] Phone app: The desktop design, made for phones; bottom tabs, full-screen player, haptics.
- [guvenlik] Signed updates: Updates are verified after download.
