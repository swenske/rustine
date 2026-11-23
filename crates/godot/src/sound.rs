//! The game's sound, played: what `rustine_game::sound` makes, pushed
//! every frame into a stream Godot plays, as little ahead as the frames
//! allow (a sound follows the ride without lag on a fast computer, and
//! never runs dry on a slow one).

use godot::builtin::{PackedVector2Array, Vector2};
use godot::classes::{AudioStreamGenerator, AudioStreamGeneratorPlayback, AudioStreamPlayer};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::sound::{Heard, Levels, Mixer, RATE};

/// The most the stream holds, seconds.
const ROOM_S: f32 = 0.5;
/// The least kept ahead, seconds, and how many frames' worth more.
const AHEAD_S: f32 = 0.06;
const FRAMES_AHEAD: f32 = 2.0;

pub struct Sound {
    player: Gd<AudioStreamPlayer>,
    playback: Option<Gd<AudioStreamGeneratorPlayback>>,
    mixer: Mixer,
    /// How many frames the stream holds when empty.
    room: Option<usize>,
    frames: Vec<[f32; 2]>,
}

impl Sound {
    /// Its player, to be put in the tree, then [`Sound::start`]ed.
    pub fn new() -> Self {
        let mut stream = AudioStreamGenerator::new_gd();
        stream.set_mix_rate(RATE);
        stream.set_buffer_length(ROOM_S);
        let mut player = AudioStreamPlayer::new_alloc();
        player.set_stream(&stream);
        Self {
            player,
            playback: None,
            mixer: Mixer::new(0x5eed),
            room: None,
            frames: Vec::new(),
        }
    }

    pub fn node(&self) -> Gd<AudioStreamPlayer> {
        self.player.clone()
    }

    /// Plays, once in the tree.
    pub fn start(&mut self) {
        self.player.play();
    }

    /// A frame `dt` long: what is heard now, and as much sound as keeps
    /// the stream a little ahead.
    pub fn frame(&mut self, heard: Heard, levels: Levels, dt: f32) {
        self.mixer.hear(heard, levels);
        if self.playback.is_none() {
            self.playback = self
                .player
                .get_stream_playback()
                .and_then(|playback| playback.try_cast().ok());
        }
        let Some(playback) = &mut self.playback else {
            return;
        };
        let free = playback.get_frames_available().max(0) as usize;
        // Empty at first: as much room as it has.
        let room = *self.room.get_or_insert(free);
        let held = room.saturating_sub(free);
        let ahead = ((AHEAD_S + FRAMES_AHEAD * dt.max(0.0)) * RATE) as usize;
        let wanted = ahead.min(room).saturating_sub(held).min(free);
        if wanted == 0 {
            return;
        }
        self.frames.resize(wanted, [0.0; 2]);
        self.mixer.fill(&mut self.frames);
        let buffer: PackedVector2Array = self
            .frames
            .iter()
            .map(|[left, right]| Vector2::new(*left, *right))
            .collect();
        playback.push_buffer(&buffer);
    }
}
