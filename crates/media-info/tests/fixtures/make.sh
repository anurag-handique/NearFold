#!/bin/sh
# Makes the test files with FFmpeg. Usage: make.sh <new folder>
# Every file is a test pattern or a tone that FFmpeg calculates. Nothing is recorded or downloaded.
set -eu
mkdir "$1"
cd "$1"
make() { ffmpeg -v error -nostdin "$@"; }
exact="-fflags +bitexact -flags:v +bitexact -flags:a +bitexact -map_metadata -1"
tone="-f lavfi -i sine=frequency=440:sample_rate=44100:duration=1.5"
picture="-f lavfi -i testsrc=size=64x48:rate=10:duration=1.5"
hindi='गीत'
tags="-metadata title=$hindi -metadata artist=Artist -metadata album=Album -metadata album_artist=Various -metadata date=2024 -metadata genre=Rock -metadata track=3/12"
low="-ac 2 -b:a 32k"

make $picture $tone $exact $tags -c:v libx264 -pix_fmt yuv420p -c:a aac $low h264-aac.mp4
make $picture $tone $exact $tags -c:v libx264 -pix_fmt yuv420p -c:a aac $low -movflags +faststart start.mp4
make $picture $exact -c:v libx264 -pix_fmt yuv420p -movflags +frag_keyframe+empty_moov fragments.mp4
make -display_rotation 90 -i start.mp4 $exact -c copy -an turned.mp4
make $picture $tone $exact $tags -c:v mpeg4 -c:a pcm_s16le -ar 8000 mpeg4-pcm.mov
make $picture $tone $exact $tags -c:v libx265 -x265-params log-level=error -pix_fmt yuv420p -c:a flac h265-flac.mkv
make $picture $tone $exact $tags -c:v libvpx-vp9 -c:a libopus $low vp9-opus.webm
make $picture $exact -c:v libvpx -f webm - > unknown-length.webm
make $picture $tone $exact $tags -c:v mpeg4 -c:a libmp3lame $low mpeg4-mp3.avi
make $picture $tone $exact $tags -c:v wmv2 -c:a wmav2 $low wmv2-wma.wmv
make $tone $exact $tags -c:a aac $low aac.m4a
make $tone $exact $tags -c:a libmp3lame $low -write_id3v1 1 counted.mp3
make $tone $exact $tags -c:a libmp3lame $low -id3v2_version 3 -write_xing 0 same-size.mp3
make $tone $exact $tags -c:a flac -ar 8000 tone.flac
make $tone $exact $tags -c:a libvorbis -ac 2 vorbis.ogg
make $tone $exact $tags -c:a libopus $low opus.opus
make $tone $exact $tags -c:a flac -ar 8000 flac.oga
make $tone $exact $tags -c:a pcm_s16le -ar 8000 pcm.wav
make $tone $exact -c:a adpcm_ms -ar 8000 adpcm.wav
make $tone $exact -c:a pcm_s16le -ar 8000 -rf64 always long.wav
make $tone $exact -c:a pcm_s16le -ar 8000 -f wav - > unknown-length.wav
make $tone $exact $tags -c:a pcm_s16be -ar 8000 -write_id3v2 1 pcm.aiff
