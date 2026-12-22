//! C6 interface sounds: the four short cues of the voice turn (VOICE-006,
//! EVENT-AUDIO-SPEC section 4). A cue carries no event, no media package and no
//! game content (the open cue is a tone, the others are short spoken words); it is the lowest audio class, never queued, and has no audio outcome
//! record (DEC-VOICE-ORB-O5-O8-20261220): its reason is only a closed name in a log line.

/// The four cues. The enum is the only thing that crosses the engine seam besides PCM, so a log
/// line can name the cue without any free text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InterfaceCue {
    /// The microphone opened.
    Open,
    /// The question was understood.
    GotIt,
    /// The question was not understood, or the turn was cancelled by the player.
    No,
    /// The turn cannot run now.
    Blocked,
}

impl InterfaceCue {
    /// Every cue, in a fixed order.
    pub const ALL: [InterfaceCue; 4] = [
        InterfaceCue::Open,
        InterfaceCue::GotIt,
        InterfaceCue::No,
        InterfaceCue::Blocked,
    ];

    /// Closed log name: `open`, `got_it`, `no`, `blocked`.
    pub const fn as_str(self) -> &'static str {
        match self {
            InterfaceCue::Open => "open",
            InterfaceCue::GotIt => "got_it",
            InterfaceCue::No => "no",
            InterfaceCue::Blocked => "blocked",
        }
    }

    /// File name under `resources/interface-sfx/`.
    pub const fn file_name(self) -> &'static str {
        match self {
            InterfaceCue::Open => "interface-open.wav",
            InterfaceCue::GotIt => "interface-got-it.wav",
            InterfaceCue::No => "interface-no.wav",
            InterfaceCue::Blocked => "interface-blocked.wav",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cue_names_and_files_are_closed_and_distinct() {
        let names: Vec<_> = InterfaceCue::ALL.iter().map(|cue| cue.as_str()).collect();
        assert_eq!(names, ["open", "got_it", "no", "blocked"]);
        let files: Vec<_> = InterfaceCue::ALL
            .iter()
            .map(|cue| cue.file_name())
            .collect();
        assert_eq!(
            files,
            [
                "interface-open.wav",
                "interface-got-it.wav",
                "interface-no.wav",
                "interface-blocked.wav"
            ]
        );
    }
}
