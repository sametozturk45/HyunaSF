//! Unit tests of `src/shared/assets/src/formats/motion/sound_script.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn sounds_are_read_in_order() {
    let script = SoundScript::parse(b"ScriptType CharacterSoundInformation\n\nSoundDataCount 2\nSoundData00 0.132 \"sound/a.wav\"\nSoundData01 0.099 \"sound/b.wav\"\n").unwrap();
    assert_eq!(script.sounds.len(), 2);
    assert_eq!(script.sounds[1], MotionSound { time: 0.099, sound_file: "sound/b.wav".to_owned() });
    assert_eq!(script.sounds[0].frame(240.0), 31);
}

#[test]
fn broken_scripts_fail_like_the_client() {
    assert!(SoundScript::parse(b"ScriptType\tMotionScript\n").is_err());
    assert!(SoundScript::parse(b"SoundDataCount 2\nSoundData00 0.1 \"a.wav\"\n").is_err());
    assert!(SoundScript::parse(b"SoundDataCount 1\nSoundData00 0.1\n").is_err());
    assert_eq!(SoundScript::parse(b"SoundDataCount 0\n").unwrap().sounds.len(), 0);
}
