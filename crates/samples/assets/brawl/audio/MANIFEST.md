# Knockabout audio manifest

All audio was generated in ElevenLabs flow PDvLmJDIx5mEEUfSwmT9 (created under the game's earlier working title), one take per item unless noted. Files are Ogg Vorbis, quality 5, 44.1 kHz; voice and sfx are mono, music is stereo.

Processing: voice and sfx had leading and trailing silence trimmed (ffmpeg silenceremove, peak detection, -55 dB) and were peak-normalized to -1 dBFS. crowd_loop was not trimmed (it is a seamless loop) and was peak-normalized to -6 dBFS so it sits under the action. Music is untouched apart from resampling 48 kHz to 44.1 kHz. Encoding was done with sox (libvorbis, -C 5) because the local ffmpeg has no libvorbis encoder.

Models: speech eleven_v4, sound effects eleven_text_to_sound_v3, music eleven_music_v2_5.

Credits: 2496 credits by per-generation cost, including the two retired announcer lines for the old title and "Lantern Market!" (38 credits) and the two renamed replacements (36 credits).

Effort files hold three short attack shouts in one take, separated by pauses; the game can play the whole file or slice it.


## Announcer

| File | Duration (s) | Voice | Line (as sent, with direction tags) | Credits | Gain (dB) |
|---|---|---|---|---|---|
| `announcer/knockabout.ogg` | 1.68 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] KNOCK... ABOUT! | 18 | +0.1 |
| `announcer/choose_your_brawler.ogg` | 1.58 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] Choose your BRAWLER! | 20 | +0.5 |
| `announcer/rook.ogg` | 0.85 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] ROOK! | 13 | +0.4 |
| `announcer/pip.ogg` | 0.87 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] PIP! | 13 | +1.0 |
| `announcer/ember.ogg` | 0.98 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] EMBER! | 14 | +0.1 |
| `announcer/clank.ogg` | 1.04 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] CLANK! | 14 | +0.3 |
| `announcer/rooftop_market.ogg` | 1.65 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] Rooftop MARKET! | 18 | +0.1 |
| `announcer/the_harbour.ogg` | 1.18 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] The HARBOUR! | 16 | +0.1 |
| `announcer/round_one.ogg` | 1.21 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] Round ONE! | 16 | +0.8 |
| `announcer/round_two.ogg` | 1.29 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] Round TWO! | 16 | +1.4 |
| `announcer/final_round.ogg` | 2.18 | David (`DduhIyyKkOosbP8VefhP`) | [dramatically] [shouting] FINAL... ROUND! | 20 | +0.3 |
| `announcer/fight.ogg` | 0.90 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] FIGHT! | 14 | +0.3 |
| `announcer/knockout.ogg` | 1.20 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] KNOCKOUT! | 15 | +0.0 |
| `announcer/double_knockout.ogg` | 1.51 | David (`DduhIyyKkOosbP8VefhP`) | [surprised] [shouting] DOUBLE KNOCKOUT! | 20 | +0.4 |
| `announcer/perfect.ogg` | 1.00 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] PERFECT! | 15 | +0.3 |
| `announcer/time.ogg` | 0.80 | David (`DduhIyyKkOosbP8VefhP`) | [shouting] TIME! | 8 | +1.1 |
| `announcer/rook_wins.ogg` | 1.73 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] ROOK... WINS! | 17 | +0.0 |
| `announcer/pip_wins.ogg` | 1.56 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] PIP... WINS! | 16 | +0.2 |
| `announcer/ember_wins.ogg` | 1.81 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] EMBER... WINS! | 18 | -0.6 |
| `announcer/clank_wins.ogg` | 1.79 | David (`DduhIyyKkOosbP8VefhP`) | [excited] [shouting] CLANK... WINS! | 18 | +0.2 |

## Brawler voices

| File | Duration (s) | Voice | Line (as sent, with direction tags) | Credits | Gain (dB) |
|---|---|---|---|---|---|
| `voice/rook_intro.ogg` | 2.41 | Nick (`i7oCeRHIZbW2A6cmVWY9`) | [warmly] [deep voice] Easy now. I'll go gentle. | 24 | +14.0 |
| `voice/rook_win.ogg` | 3.52 | Nick (`i7oCeRHIZbW2A6cmVWY9`) | [chuckles] [warmly] No hard feelings, friend. Up you get. | 28 | +8.6 |
| `voice/rook_effort.ogg` | 3.98 | Nick (`i7oCeRHIZbW2A6cmVWY9`) | [grunts] [shouting] Hup! [pause] Hrahh! [pause] HEAVE! | 27 | +2.8 |
| `voice/rook_hurt.ogg` | 1.61 | Nick (`i7oCeRHIZbW2A6cmVWY9`) | [grunts in pain] Oof! | 11 | +14.1 |
| `voice/rook_ko.ogg` | 3.68 | Nick (`i7oCeRHIZbW2A6cmVWY9`) | [groaning] Ohhh... timber... | 14 | +18.5 |
| `voice/pip_intro.ogg` | 2.75 | Jordan (`OwEAPhTFInN6VSRT9QXm`) | [mischievously] Special delivery! Sign right here! | 25 | +0.2 |
| `voice/pip_win.ogg` | 3.15 | Jordan (`OwEAPhTFInN6VSRT9QXm`) | [laughs] Too slow! Gotta ride! | 15 | +0.0 |
| `voice/pip_effort.ogg` | 2.96 | Jordan (`OwEAPhTFInN6VSRT9QXm`) | [shouting] Hya! [pause] Yah! [pause] Hiyah! | 22 | -0.6 |
| `voice/pip_hurt.ogg` | 1.74 | Jordan (`OwEAPhTFInN6VSRT9QXm`) | [pained] Ow, ow! | 8 | +1.1 |
| `voice/pip_ko.ogg` | 4.31 | Jordan (`OwEAPhTFInN6VSRT9QXm`) | [groaning] Aww man... return to sender... | 20 | +11.2 |
| `voice/ember_intro.ogg` | 2.61 | Brandi (`Uuq7wjdJJiAhhZor3Drz`) | [confidently] Gloves up, sweetheart. Let's dance. | 24 | +1.0 |
| `voice/ember_win.ogg` | 2.84 | Brandi (`Uuq7wjdJJiAhhZor3Drz`) | [laughs] [sassy] Champ's still the champ. | 20 | +2.6 |
| `voice/ember_effort.ogg` | 2.76 | Brandi (`Uuq7wjdJJiAhhZor3Drz`) | [shouting] Hah! [pause] Hyah! [pause] Take that! | 24 | +1.1 |
| `voice/ember_hurt.ogg` | 1.01 | Brandi (`Uuq7wjdJJiAhhZor3Drz`) | [pained] Ugh! | 6 | +4.2 |
| `voice/ember_ko.ogg` | 2.77 | Brandi (`Uuq7wjdJJiAhhZor3Drz`) | [shouting] No way... not like this... | 18 | +0.4 |
| `voice/clank_intro.ogg` | 2.57 | AGEIS-7 (`55AvudlJMfCwL9pocDVh`) | [cheerfully] Splendid! Shall we begin, sir? | 55 | -0.3 |
| `voice/clank_win.ogg` | 3.33 | AGEIS-7 (`55AvudlJMfCwL9pocDVh`) | [cheerfully] Most satisfactory. Tea, anyone? | 55 | -0.5 |
| `voice/clank_effort.ogg` | 3.06 | AGEIS-7 (`55AvudlJMfCwL9pocDVh`) | [shouting] Hup! [pause] Pardon! [pause] Excuse me! | 63 | +0.1 |
| `voice/clank_hurt.ogg` | 2.24 | AGEIS-7 (`55AvudlJMfCwL9pocDVh`) | [surprised] Oh! Most irregular! | 40 | +1.0 |
| `voice/clank_ko.ogg` | 4.72 | AGEIS-7 (`55AvudlJMfCwL9pocDVh`) | [slowly] Winding... down... terribly... sorry... | 60 | +3.3 |

## Sound effects

| File | Duration (s) | Prompt | Credits | Gain (dB) |
|---|---|---|---|---|
| `sfx/whoosh_light.ogg` | 0.40 | Quick light air whoosh of a fast punch swing, short crisp swish, close-mic (0.5 s, influence 0.6) | 1 | +0.7 |
| `sfx/whoosh_heavy.ogg` | 0.46 | Heavy deep air whoosh of a big haymaker swing, thick low swoosh, close-mic (0.8 s, influence 0.6) | 1 | +16.4 |
| `sfx/punch_light.ogg` | 0.48 | Snappy cartoon punch impact, light jab hitting a padded body, crisp punchy thwack, close-mic (0.5 s, influence 0.6) | 1 | +8.9 |
| `sfx/punch_heavy.ogg` | 0.45 | Big meaty cartoon punch impact, heavy fist slamming into a body, deep thump with a punchy crack, arcade fighting game style (0.8 s, influence 0.6) | 1 | +6.9 |
| `sfx/ko_fall.ogg` | 1.00 | Body falling flat onto a wooden deck, heavy thud with a small bounce and creaking planks (1.5 s, influence 0.5) | 3 | +2.6 |
| `sfx/bell.ogg` | 1.82 | Boxing ring bell struck twice, ding ding, bright metallic ring with short decay (2 s, influence 0.6) | 3 | +11.5 |
| `sfx/crowd_cheer.ogg` | 4.95 | Excited outdoor crowd cheering and whistling after a knockout, big roar that swells then settles (5 s, influence 0.5) | 8 | +20.4 |
| `sfx/crowd_gasp.ogg` | 1.37 | Crowd gasping together in surprise, sharp collective ooh (1.5 s, influence 0.5) | 3 | +18.4 |
| `sfx/crowd_loop.ogg` | 10.00 | Steady ambient crowd murmur at an outdoor night market fight, many people chattering, occasional distant shout, even level (10 s, influence 0.4, loop on) | 17 | +18.7 |
| `sfx/menu_move.ogg` | 0.32 | Single crisp woodblock tap, bright short percussive click, loud and clean, game menu cursor sound (0.5 s, influence 0.7; second take, first take was near silent) | 2 | +0.2 |
| `sfx/menu_select.ogg` | 0.67 | Bright game menu confirm sound, punchy taiko tap with a small metallic chime, clean and satisfying (0.8 s, influence 0.7) | 1 | +5.2 |
| `sfx/clank_ratchet.ogg` | 0.68 | Clockwork wind-up key being turned, tin toy ratchet clicks, metallic winding (1.2 s, influence 0.6) | 2 | +8.3 |

## Music

| File | Duration (s) | Channels | Prompt | Credits |
|---|---|---|---|---|
| `music/title.ogg` | 50.00 | stereo | Instrumental, no vocals, 50 seconds. Energetic festival fight anthem: pounding taiko drums, bright plucked strings and koto-like arpeggios, bamboo flute accents, driving modern synth bass and crisp electronic percussion, fast tempo around 150 BPM, celebratory and heroic. (duration 50 s, instrumental) | 375 |
| `music/market.ogg` | 75.00 | stereo | Instrumental, no vocals. Upbeat night market groove for a fighting game stage, loopable with a steady energy from start to end and no fade out. Funky syncopated drum groove with hand percussion and woodblock, plucked pipa-like strings and bright mallet melodies, warm electric bass, light synth pads, medium-fast tempo around 118 BPM, playful and lively, crisp modern production. (duration 75 s, instrumental) | 562 |
| `music/harbor.ogg` | 75.00 | stereo | Instrumental, no vocals. Rousing sea shanty energy for a fighting game stage, loopable with steady energy and no fade out. Stomping punchy rock drums and claps, accordion and fiddle carrying a bold folk melody, plucked mandolin, driving upright bass, rhythmic 6/8 swing feel at a brisk tempo, rowdy and triumphant, crisp modern production. (duration 75 s, instrumental) | 562 |
| `music/victory.ogg` | 6.00 | stereo | Instrumental, no vocals. Short triumphant victory fanfare: a big taiko drum hit, rising plucked string flourish and bright brass stab, ending on a ringing major chord. Celebratory and punchy. (duration 5 s requested, 6 s returned, instrumental) | 38 |

## Effort slices

The game plays one shout at a time, so each `voice/<id>_effort.ogg` take was cut into its three shouts with sox (trimmed at the gaps found by a 10 ms RMS envelope above -35 dBFS, 30 ms lead-in, 80 ms tail, 30 ms fade out, Vorbis quality 5): `voice/<id>_effort_1.ogg` to `_3.ogg`. Rook's take opens with a quiet breath before "Hup!", which was left out; Ember's third slice keeps both syllables of "Take that!". The whole takes stay alongside.
