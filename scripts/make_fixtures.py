#!/usr/bin/env python3
"""Generate tiny, REAL media fixtures for Lumen (H.264/AAC video, MP3 audio, art, NFO, subtitles).
Only the Python standard library and an ffmpeg executable with libx264/aac/libmp3lame are required.
Output is synthetic (testsrc2/sine); it is not part of the product and is safe to regenerate.
"""
import argparse
import os
import pathlib
import shutil
import subprocess
import sys

def run(ffmpeg, args):
    result = subprocess.run([ffmpeg, '-hide_banner', '-loglevel', 'error', '-nostdin', '-y'] + args, capture_output=True, text=True, encoding='utf-8', errors='replace')
    if result.returncode != 0:
        raise RuntimeError('ffmpeg failed: ' + result.stderr[-1800:])

def main():
    root = pathlib.Path(__file__).resolve().parent.parent
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', default=str(root / 'fixtures' / 'generated' / 'media'), help='fixture root (contains Movies, TV and Music)')
    parser.add_argument('--ffmpeg', default=os.environ.get('FFMPEG', 'ffmpeg'), help='ffmpeg executable (default: env FFMPEG or ffmpeg on PATH)')
    parser.add_argument('--force', action='store_true', help='replace an existing output directory')
    args = parser.parse_args()
    ffmpeg = args.ffmpeg
    if not shutil.which(ffmpeg):
        parser.error('ffmpeg not found: ' + ffmpeg + ' (install ffmpeg or pass --ffmpeg)')
    media = pathlib.Path(args.out).expanduser().resolve()
    if media.exists():
        if not args.force:
            parser.error('output already exists: ' + str(media) + ' (pass --force to regenerate)')
        shutil.rmtree(media)
    def ff(extra):
        run(ffmpeg, extra)
    def video(out, seconds, freq, size='640x360'):
        ff(['-f', 'lavfi', '-i', 'testsrc2=size=' + size + ':rate=24', '-f', 'lavfi', '-i', 'sine=frequency=' + str(freq) + ':sample_rate=48000', '-t', str(seconds), '-c:v', 'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-b:a', '96k', '-movflags', '+faststart', '-shortest', str(out)])
    def image(out, size, color):
        ff(['-f', 'lavfi', '-i', 'color=c=' + color + ':s=' + size, '-frames:v', '1', str(out)])
    for d in ['Movies/Lumen Test Movie (2024)', 'Movies/2001 A Space Odyssey (1968)', 'TV/Orbital Shift/Season 01', 'Music/Test Artist/Signals']:
        (media / d).mkdir(parents=True, exist_ok=True)
    movie = media / 'Movies/Lumen Test Movie (2024)'
    video(movie / 'Lumen Test Movie (2024).mp4', 12, 440)
    image(movie / 'poster.jpg', '300x450', '0x2563eb')
    image(movie / 'fanart.jpg', '640x360', '0x0f172a')
    (movie / 'Lumen Test Movie (2024).en.srt').write_text('1\n00:00:00,500 --> 00:00:03,000\nHello from Lumen.\n\n2\n00:00:04,000 --> 00:00:07,250\n流媒体，轻装上阵。\n', encoding='utf-8')
    (movie / 'Lumen Test Movie (2024).zh.forced.srt').write_text('1\n00:00:01,000 --> 00:00:04,000\n来自 Lumen 的问候。\n', encoding='utf-8')
    (movie / 'Lumen Test Movie (2024).nfo').write_text('''<?xml version="1.0" encoding="UTF-8"?>
<movie><title>Lumen Test Movie</title><originaltitle>流明测试影片</originaltitle><sorttitle>Lumen Test Movie</sorttitle><plot>A tiny H.264 and AAC clip used to verify scanning, direct play and adaptive streaming. 轻量、快速、自托管。</plot><year>2024</year><premiered>2024-05-17</premiered><runtime>1</runtime><rating>8.4</rating><mpaa>PG-13</mpaa><tagline>Small server. Big picture.</tagline><genre>Science Fiction</genre><genre>Drama</genre><studio>Lumen Pictures</studio><tag>demo</tag><director>Ada Director</director><credits>Grace Writer</credits><actor><name>Lin Actor</name><role>Pilot</role><type>Actor</type></actor><imdbid>tt1234567</imdbid><tmdbid>987654</tmdbid></movie>''', encoding='utf-8')
    video(media / 'Movies/2001 A Space Odyssey (1968)' / '2001 A Space Odyssey (1968).mp4', 5, 523)
    (media / 'TV/Orbital Shift' / 'tvshow.nfo').write_text('''<tvshow><title>Orbital Shift</title><plot>Two short episodes orbiting a very small server.</plot><year>2025</year><premiered>2025-02-01</premiered><rating>8.1</rating><genre>Sci-Fi</genre><studio>Orbit Works</studio><tvdbid>424242</tvdbid></tvshow>''', encoding='utf-8')
    image(media / 'TV/Orbital Shift' / 'poster.jpg', '300x450', '0x0891b2')
    show = media / 'TV/Orbital Shift/Season 01'
    video(show / 'Orbital Shift S01E01.mp4', 8, 392)
    video(show / 'Orbital Shift S01E02.mp4', 7, 494)
    (show / 'Orbital Shift S01E01.nfo').write_text('''<episodedetails><title>Cold Start</title><plot>The server wakes up in low orbit.</plot><season>1</season><episode>1</episode><aired>2025-02-01</aired><runtime>1</runtime><rating>8.0</rating></episodedetails>''', encoding='utf-8')
    (show / 'Orbital Shift S01E02.nfo').write_text('''<episodedetails><title>Warm Cache</title><plot>A second pass over the telemetry.</plot><season>1</season><episode>2</episode><aired>2025-02-08</aired><runtime>1</runtime></episodedetails>''', encoding='utf-8')
    (show / 'Orbital Shift S01E01.en.srt').write_text('1\n00:00:00,300 --> 00:00:04,000\nOrbital Shift, episode one.\n', encoding='utf-8')
    music = media / 'Music/Test Artist/Signals'
    ff(['-f', 'lavfi', '-i', 'sine=frequency=660:sample_rate=44100:duration=4', '-c:a', 'libmp3lame', '-b:a', '128k', '-metadata', 'title=First Light', '-metadata', 'artist=Test Artist', '-metadata', 'album=Signals', str(music / '01 - First Light.mp3')])
    ff(['-f', 'lavfi', '-i', 'sine=frequency=880:sample_rate=44100:duration=4', '-c:a', 'libmp3lame', '-b:a', '128k', '-metadata', 'title=Night Signal', '-metadata', 'artist=Test Artist', '-metadata', 'album=Signals', str(music / '02 - Night Signal.mp3')])
    (music / 'album.nfo').write_text('''<album><title>Signals</title><plot>Two synthetic tones for the test suite.</plot><year>2025</year><genre>Electronic</genre><artist>Test Artist</artist><studio>Test Artist</studio></album>''', encoding='utf-8')
    image(music / 'cover.jpg', '300x300', '0x7c3aed')
    print('Fixtures ready at', media)
    for path in sorted(media.rglob('*')):
        if path.is_file():
            print(path.stat().st_size, path.relative_to(media))

if __name__ == '__main__':
    try:
        main()
    except RuntimeError as exc:
        print(exc, file=sys.stderr)
        sys.exit(1)
