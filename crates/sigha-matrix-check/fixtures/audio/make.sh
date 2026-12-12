#!/bin/sh
# Make one small real audio file per format the matrix lists, here, on this
# machine. The output is not checked in: the repository is code, and a sample an
# encoder wrote is not code. Run it into `fixtures/audio/` (which git ignores),
# then open those files with the program and report the numbers.
#
# Nothing in the suite reads these any more. The matrix tests that used to read
# frozen copies of them went on 12 December with the rest of the fixture files.
#
# A single tone, 0.15 s, one channel. Small enough to read in a diff and real
# enough to decode: an encoder wrote it, so a decoder has to earn its output.
#
#   sh make.sh
set -e
cd "$(dirname "$0")"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# 22050 Hz for everything that accepts it; 32000 for AC-3, 48000 for Opus.
ffmpeg -v error -y -f lavfi -i "sine=frequency=440:sample_rate=22050:duration=0.15" -ac 1 "$TMP/t22.wav"
ffmpeg -v error -y -f lavfi -i "sine=frequency=440:sample_rate=32000:duration=0.15" -ac 1 "$TMP/t32.wav"
ffmpeg -v error -y -f lavfi -i "sine=frequency=440:sample_rate=44100:duration=0.15" -ac 1 "$TMP/t44.wav"
ffmpeg -v error -y -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=0.15" -ac 1 "$TMP/t48.wav"

ffmpeg -v error -y -i "$TMP/t22.wav" -c:a pcm_s16le                       wav.wav
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a flac -compression_level 5      flac.flac
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a libmp3lame -b:a 32k            mp3.mp3
# Two Layer II files on purpose: MPEG-1 (44100 Hz) is what the mp2 decoder
# takes, MPEG-2 (22050 Hz) is refused by name. One matrix cell, two outcomes.
ffmpeg -v error -y -i "$TMP/t44.wav" -c:a mp2 -b:a 128k                  mp2.mp2
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a mp2 -b:a 64k                   mp2-mpeg2.mp2
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a aac -b:a 32k -f adts           aac.aac
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a libvorbis -q:a 0               ogg.ogg
ffmpeg -v error -y -i "$TMP/t48.wav" -c:a libopus -b:a 24k               opus.opus
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a aac -b:a 32k                   m4a.m4a
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a flac                           mka.mka
ffmpeg -v error -y -i "$TMP/t32.wav" -c:a ac3 -b:a 64k                   ac3.ac3
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a pcm_s16be                      aiff.aiff
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a pcm_s16be -f au                au.au
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a pcm_s16le -f caf              caf.caf
ffmpeg -v error -y -i "$TMP/t22.wav" -c:a wmav2 -b:a 32k                 wma.wma

ls -l
