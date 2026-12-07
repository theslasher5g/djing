# Changelog

## 0.1.0 (2026-12-07)

First release: all six phases of `PROMPT.md`.

- **Library:** import of the rekordbox XML export (read only), Library Check (duplicates, missing key/BPM,
  cues, low bit rate, missing artist/genre, missing files, CSV export, ignore list), Track Prep (intro, break,
  drop and outro cues), backup reminder after 14 days.
- **Sets:** Track Finder (key, tempo with half/double time, genre, play count, transition notes), Set Planner
  (energy, warnings, saved sets), Auto Sorter (rising tempo, harmonic order), Bridge Builder.
- **Recordings:** Set Report (summary, BPM curve, key order, most played), Tracklist with timestamps,
  Loudness Check of WAV recordings (EBU R128 loudness, loudness range, true peak, clipping, sudden jumps).
- **More:** Practice Log, Wishlist, Gig Checklists, Calculators (bars to time, loop length, BPM converter).
- **Reels:** Clip Builder (phone video plus WAV into a 1080 × 1920 clip with title and subtitles, needs
  ffmpeg), Beat Markers (drops and ends of breaks as cut points), Reel Stats.
- Desktop app `kovar.exe` and command-line tool `dj.exe` sharing one local database. No network access.

Known limits: the rekordbox XML format and the audio thresholds are tested only with synthetic data so far,
see `docs/DECISIONS.md`. The Windows build is cross-compiled and not yet tested on a Windows machine.
