window.VST_DATA = {
  "release": {
    "version": "v0.3.0",
    "date": "18 Dec 2026"
  },
  "defaultSuite": "breakers",
  "suites": [
    {
      "id": "aldebaran",
      "name": "Aldebaran Audio",
      "description": "Vocal tools: real-time and graphical pitch correction, key and tempo detection, choir and doubling",
      "mb": "34.1",
      "guides": 5,
      "defaultPlugin": "VocalPitch Pro",
      "series": [
        {
          "name": null,
          "plugins": [
            {
              "name": "Chorale",
              "kind": "Choir",
              "description": "Choir effect: one voice becomes 4 to 32 singers, each with its own pitch, timing, vibrato and voice, placed on a stage",
              "image": "../../assets/previews/chorale_hero.webp"
            },
            {
              "name": "KeySense",
              "kind": "Key & tempo",
              "description": "Key, scale, reference tuning and tempo detection; sends the key to every Aldebaran tuner in the project",
              "image": "../../assets/previews/keysense_hero.webp"
            },
            {
              "name": "Tandem",
              "kind": "Vocal doubler",
              "description": "Vocal doubler: a second voice or a pair, with its own pitch, timing, vibrato and timbre, in unison or an octave away",
              "image": "../../assets/previews/tandem_hero.webp"
            },
            {
              "name": "VocalPitch Pro",
              "kind": "Pitch editor",
              "description": "Graphical pitch and timing editor: real-time tuning to the key, note-by-note editing on a pitch graph, timing fixes, up to four harmonies",
              "image": "../../assets/previews/vocalpitch_pro_hero.webp"
            },
            {
              "name": "VocalPitch RT",
              "kind": "Real-time pitch",
              "description": "Real-time pitch correction for voices and solo instruments, from natural tuning to the hard-tuned sound, with zero latency available",
              "image": "../../assets/previews/vocalpitch_rt_hero.webp"
            }
          ]
        }
      ]
    },
    {
      "id": "audiocrew",
      "name": "Audio Crew",
      "description": "Creative rhythm effects: a shaped multi-effect, tape-style half-speed and tape stops",
      "mb": "22.0",
      "guides": 3,
      "defaultPlugin": "SoundSculptor",
      "series": [
        {
          "name": null,
          "plugins": [
            {
              "name": "DragTime",
              "kind": "Tape slowdown",
              "description": "Tape-style slowdown: half-speed, third-speed and slower, locked to the song",
              "image": "../../assets/previews/dragtime_hero.webp"
            },
            {
              "name": "PowerDown",
              "kind": "Tape stop",
              "description": "Tape stops, dives, stutters and backspins in time with the song",
              "image": "../../assets/previews/powerdown_hero.webp"
            },
            {
              "name": "SoundSculptor",
              "kind": "Modular multi-effect",
              "description": "Shaped multi-effect: twelve effects and two tools in a chain, moved by drawn waves and by the music, in up to three bands",
              "image": "../../assets/previews/soundsculptor_hero.webp"
            }
          ]
        }
      ]
    },
    {
      "id": "breakers",
      "name": "Breakers Audio",
      "description": "Hardware-style processors in six series: channel strips, compressors, EQs, tape, vocal tools and drum triggering",
      "mb": "238.9",
      "guides": 38,
      "defaultPlugin": "C-FET 76",
      "series": [
        {
          "name": "Classics Series",
          "plugins": [
            {
              "name": "C-Bus 4000G",
              "kind": "Bus compressor",
              "description": "Console master bus compressor (G series) with external side chain and autofade",
              "image": "../../assets/previews/c_bus_4000g.webp"
            },
            {
              "name": "C-FET 76",
              "kind": "FET compressor",
              "description": "FET compressor/limiter with two revisions and All mode",
              "image": "../../assets/previews/c_fet_76_hero.webp"
            },
            {
              "name": "C-Opto 2A",
              "kind": "Tube opto",
              "description": "Tube opto compressor/limiter",
              "image": "../../assets/previews/c_opto_2a_hero.webp"
            },
            {
              "name": "C-Opto 3A",
              "kind": "Solid-state opto",
              "description": "Solid-state opto compressor/limiter",
              "image": "../../assets/previews/c_opto_3a_hero.webp"
            },
            {
              "name": "C-Strip 4000E",
              "kind": "Channel strip",
              "description": "Large-format console channel strip: filters, four-band EQ, compressor/limiter, expander/gate",
              "image": "../../assets/previews/c_strip_4000e_hero.webp"
            }
          ]
        },
        {
          "name": "Core Series",
          "plugins": [
            {
              "name": "B-Bender",
              "kind": "Pitch & formant",
              "description": "Voice pitch and formant shifter: bends a voice's notes and character in real time, with modulation",
              "image": "../../assets/previews/b_bender_hero.webp"
            },
            {
              "name": "B-Comp",
              "kind": "Compressor",
              "description": "Compressor: Punch, tempo-synced release, auto makeup, parallel mix, analog character, limiter, VU meter",
              "image": "../../assets/previews/b_comp_hero.webp"
            },
            {
              "name": "B-DeBreath",
              "kind": "Breath remover",
              "description": "Breath remover: automatic breath detection with look-ahead fades, voice and breath paths, room tone",
              "image": "../../assets/previews/b_debreath.webp"
            },
            {
              "name": "B-Delay",
              "kind": "Hybrid delay",
              "description": "Hybrid delay: tape-style time changes, modulation, ping pong, feedback filters, LoFi, analog character",
              "image": "../../assets/previews/b_delay_hero.webp"
            },
            {
              "name": "B-Double",
              "kind": "Doubler",
              "description": "Six-voice detuner: one take becomes two, four or six voices, detuned, delayed and spread across the stereo field",
              "image": "../../assets/previews/b_double_hero.webp"
            },
            {
              "name": "B-Fader",
              "kind": "Vocal rider",
              "description": "Automatic vocal gain rider: rides the vocal toward a target within a range, follows the music via side chain, Live mode with Spill, writes/reads its fader as automation",
              "image": "../../assets/previews/b_fader_hero.webp"
            },
            {
              "name": "B-Harmony",
              "kind": "Harmonizer",
              "description": "Eight-voice vocal harmonizer: graph harmonies, MIDI and generated chords in key, per-voice formant, delay, filter and pan, nine modulators",
              "image": "../../assets/previews/b_harmony_hero.webp"
            },
            {
              "name": "B-LUFS",
              "kind": "Loudness meter",
              "description": "Loudness meter: momentary, short term, long term by three methods (EBU, LM1, dialog), loudness range, true peak, warnings and counters, history graph, real-time and off-line CSV logs, mono to 5.1",
              "image": "../../assets/previews/b_lufs_main.webp"
            },
            {
              "name": "B-Max2",
              "kind": "Peak limiter",
              "description": "Mastering peak maximizer: look-ahead brickwall limiter with automatic release, dither and noise shaping",
              "image": "../../assets/previews/b_max2_hero.webp"
            },
            {
              "name": "B-Max3",
              "kind": "Multiband limiter",
              "description": "Five-band mastering peak maximizer: linear-phase bands under one central limiter, per band Gain/Priority/Release, Separation, profiles, dither and noise shaping",
              "image": "../../assets/previews/b_max3_hero.webp"
            },
            {
              "name": "B-Pitch",
              "kind": "Graphical pitch",
              "description": "Graphical pitch correction: scans the track as it plays, cuts it into notes, piano-roll editing with eight tools, per-note Speed/Note Transition/Ratio, natural and synthetic vibrato, microtonal scales, MIDI export",
              "image": "../../assets/previews/b_pitch_hero.webp"
            },
            {
              "name": "B-Pitch RT",
              "kind": "Real-time pitch",
              "description": "Real-time pitch correction: Speed and Note Transition, Tolerance, Vibrato, Correction %, the keyboard's five note rules and range, reference tone or MIDI target pitch, zero latency (or Low / High Quality), MIDI Learn",
              "image": "../../assets/previews/b_pitch_rt_hero.webp"
            },
            {
              "name": "B-Reverb",
              "kind": "FIR reverb",
              "description": "Algorithmic FIR reverb: synthesized impulse responses with shaped envelopes, time filters, echoes, dynamics, modulation",
              "image": "../../assets/previews/b_reverb.webp"
            },
            {
              "name": "B-Stereo",
              "kind": "Stereo imager",
              "description": "Stereo image processor: width, asymmetry, rotation and a phase-compensated bass shuffler, with M/S input, polarity and swap correction",
              "image": "../../assets/previews/b_stereo_hero.webp"
            }
          ]
        },
        {
          "name": "Florence Series",
          "plugins": [
            {
              "name": "F-Channel",
              "kind": "Channel strip",
              "description": "Channel strip: four-band EQ with analyzer, gate/expander and compressor with side chains, clip guard, fader, rotation",
              "image": "../../assets/previews/f_channel_hero.webp"
            },
            {
              "name": "F-Comp",
              "kind": "Compressor / expander",
              "description": "Program compressor/expander: five controls, ARC, Electro/Opto, Warm/Smooth, mix, trim, output limiter",
              "image": "../../assets/previews/f_comp_hero.webp"
            },
            {
              "name": "F-Vox",
              "kind": "Vocal dynamics",
              "description": "Vocal dynamics in three controls: gate, compressor with automatic makeup, output limiter",
              "image": "../../assets/previews/f_vox_hero.webp"
            }
          ]
        },
        {
          "name": "Guild Series",
          "plugins": [
            {
              "name": "G-DrumTrigger",
              "kind": "Drum trigger",
              "description": "Drum replacement and reinforcement: eight sample slots per track, bleed suppression from the other drum tracks, a transient-driven gate, MIDI in/out and MIDI capture",
              "image": "../../assets/previews/g_drumtrigger_main.webp"
            },
            {
              "name": "G-Tube2",
              "kind": "Tube saturator",
              "description": "Dual-stage tube saturator: even-harmonic Beauty and odd-harmonic Beast stages, transformer, bass relief, tone shelves, THD meter, up to 8x oversampling",
              "image": "../../assets/previews/g_tube2_hero.webp"
            },
            {
              "name": "G-TubeMini",
              "kind": "Triode drive",
              "description": "One-knob triode drive with a cathode follower and transformer",
              "image": "../../assets/previews/g_tubemini_hero.webp"
            }
          ]
        },
        {
          "name": "Session Series",
          "plugins": [
            {
              "name": "S-BigVocal",
              "kind": "Vocal channel",
              "description": "Vocal channel on a few knobs: LoCut/HiCut/MidDip, 6 kHz de-esser, one-knob compressor, Lows/Presence/Air, Focus band, tube and solid-state saturation, Mix",
              "image": "../../assets/previews/s_bigvocal_hero.webp"
            },
            {
              "name": "S-Channel",
              "kind": "Channel strip",
              "description": "All-in-one channel strip: Pre, Gate, DS, EQ and Comp modules in any order, each in ST/DUO/MS, and a master section",
              "image": "../../assets/previews/s_channel_hero.webp"
            },
            {
              "name": "S-Effects",
              "kind": "Multi-effects",
              "description": "Effects unit on six faders (EQ, Distortion, Reverb, Short Delay, Long Delay, Pitch), each with three colors and clear; Direct switch, echo throws, ducking",
              "image": "../../assets/previews/s_effects_hero.webp"
            },
            {
              "name": "S-Space",
              "kind": "Delay & reverb",
              "description": "Delay and reverb console: Tape, Throw, Slap and Crowd delays routed into Plate, Room, Hall and Space reverbs",
              "image": "../../assets/previews/s_space_hero.webp"
            },
            {
              "name": "S-Stack",
              "kind": "Vocal alignment",
              "description": "Vocal alignment: puts doubles, harmonies and backing vocals in time and in tune with their lead",
              "image": "../../assets/previews/s_stack_main.webp"
            },
            {
              "name": "S-Tame",
              "kind": "Vocal smoother",
              "description": "Vocal smoother: dynamic De-Box, De-Harsh and De-Ess bands in series",
              "image": "../../assets/previews/s_tame_hero.webp"
            },
            {
              "name": "S-Vocals",
              "kind": "Vocal chain",
              "description": "Vocal chain on six faders (Bass, Treble, Compress, Reverb, Delay, Pitch), each with three colors and clear",
              "image": "../../assets/previews/s_vocals_hero.webp"
            }
          ]
        },
        {
          "name": "Vintage Series",
          "plugins": [
            {
              "name": "V-ADT 66",
              "kind": "Tape doubler",
              "description": "Tape double tracker: two tape machines for a second-performance double, plus tape flanging and phasing",
              "image": "../../assets/previews/v_adt_66_hero.webp"
            },
            {
              "name": "V-Master 410",
              "kind": "Mastering console",
              "description": "Mastering transfer console: tape equalization, a stepped equalizer, a diode limiter, a spreader and a meter bridge",
              "image": "../../assets/previews/v_master_410_hero.webp"
            },
            {
              "name": "V-Mu 670",
              "kind": "Tube limiter",
              "description": "Stereo variable-mu tube limiter",
              "image": "../../assets/previews/v_mu_670_hero.webp"
            },
            {
              "name": "V-PEQ 1A",
              "kind": "Program EQ",
              "description": "Passive tube program equalizer",
              "image": "../../assets/previews/v_peq_1a_hero.webp"
            },
            {
              "name": "V-Tape 15",
              "kind": "Tape echo",
              "description": "Tube quarter-inch tape machine with tape delay",
              "image": "../../assets/previews/v_tape_15_hero.webp"
            },
            {
              "name": "V-Tape 37",
              "kind": "4-track tape",
              "description": "Four-track one-inch tube tape machine: tape color and compression, wow and flutter, tape delay",
              "image": "../../assets/previews/v_tape_37_hero.webp"
            }
          ]
        }
      ]
    },
    {
      "id": "fantastic",
      "name": "FantasticPlugins",
      "description": "Modern mixing tools in one flat style: EQ, compressor, limiter, multiband, de-esser, gate, reverb, distortion and delay",
      "mb": "62.5",
      "guides": 9,
      "defaultPlugin": "Contour EQ",
      "series": [
        {
          "name": null,
          "plugins": [
            {
              "name": "Canopy",
              "kind": "Mastering limiter",
              "description": "Mastering limiter with 8 styles, true peak limiting, loudness metering and dither",
              "image": "../../assets/previews/canopy_hero.webp"
            },
            {
              "name": "Cellar",
              "kind": "Algorithmic reverb",
              "description": "Algorithmic reverb with stepless room models, Decay Rate EQ, Post EQ and decay visualization",
              "image": "../../assets/previews/cellar_hero.webp"
            },
            {
              "name": "Contour EQ",
              "kind": "Dynamic EQ",
              "description": "24-band dynamic parametric EQ with spectrum display, EQ Match and EQ Sketch",
              "image": "../../assets/previews/contour_eq_hero.webp"
            },
            {
              "name": "Kiln",
              "kind": "Multiband saturation",
              "description": "Multiband distortion and saturation: 26 tube, tape, amp, transformer, saturation and FX styles, with drag-and-drop modulation",
              "image": "../../assets/previews/kiln_hero.webp"
            },
            {
              "name": "Latch",
              "kind": "Gate / expander",
              "description": "Gate/expander with six styles (incl. upward expansion and ducking) and an expert side chain",
              "image": "../../assets/previews/latch_hero.webp"
            },
            {
              "name": "Refrain",
              "kind": "Stereo delay",
              "description": "Stereo delay with 16 taps, five effects, six character filters in the feedback and drag-and-drop modulation",
              "image": "../../assets/previews/refrain_hero.webp"
            },
            {
              "name": "Shush",
              "kind": "De-esser",
              "description": "De-esser with Single Vocal detection, split band processing and a trigger spectrum",
              "image": "../../assets/previews/shush_hero.webp"
            },
            {
              "name": "Taper",
              "kind": "Compressor",
              "description": "Compressor with 14 styles, analog character, side chain EQ and oversampling",
              "image": "../../assets/previews/taper_hero.webp"
            },
            {
              "name": "Terrace",
              "kind": "Multiband dynamics",
              "description": "Multiband compressor/expander with up to 6 freely placed bands and Dynamic Phase processing",
              "image": "../../assets/previews/terrace_hero.webp"
            }
          ]
        }
      ]
    },
    {
      "id": "folkvang",
      "name": "Folkvang Audio",
      "description": "Vintage algorithmic reverb with 22 modes",
      "mb": "6.7",
      "guides": 1,
      "defaultPlugin": "EraVerb",
      "series": [
        {
          "name": null,
          "plugins": [
            {
              "name": "EraVerb",
              "kind": "Algorithmic reverb",
              "description": "Vintage algorithmic reverb, 22 modes: the halls, plates, rooms and gated sounds of the first digital reverbs, with their converters and modulation, or clean",
              "image": "../../assets/previews/eraverb_hero.webp"
            }
          ]
        }
      ]
    },
    {
      "id": "nucleon",
      "name": "Nucleon Audio",
      "description": "Mastering and character: the Exosphere mastering workstation and a record player emulator",
      "mb": "20.8",
      "guides": 2,
      "defaultPlugin": "Exosphere",
      "series": [
        {
          "name": null,
          "plugins": [
            {
              "name": "Exosphere",
              "kind": "Mastering workstation",
              "description": "Mastering suite: a reorderable chain of up to 21 modules, an assistant (Navigator), reference tracks, codec preview, dither and full metering",
              "image": "../../assets/previews/exosphere_hero.webp"
            },
            {
              "name": "Shellac",
              "kind": "Record emulator",
              "description": "Record player emulator: decade, RPM, spindown, lo-fi sampler, wear, mechanical and electrical noise, dust, scratches and warp",
              "image": "../../assets/previews/shellac_hero.webp"
            }
          ]
        }
      ]
    }
  ]
};
