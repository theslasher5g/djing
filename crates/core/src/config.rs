//! Configuration from `dj.toml` (optional). Missing values get defaults.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// The whole configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub check: CheckConfig,
    pub prep: PrepConfig,
    pub finder: FinderConfig,
    pub planner: PlannerConfig,
    pub tracklist: TracklistConfig,
    pub loudness: LoudnessConfig,
    pub reels: ReelsConfig,
}

/// Settings for the Reels page (Clip Builder and Beat Markers).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReelsConfig {
    /// ffmpeg program: a full path, or "ffmpeg" to look it up in PATH.
    pub ffmpeg: String,
    /// A rise of the bass energy of at least this many dB is a cut point.
    pub marker_db: f64,
    /// A rise of at least this many dB counts as "strong" (a drop).
    pub strong_db: f64,
}

impl Default for ReelsConfig {
    fn default() -> Self {
        Self {
            ffmpeg: "ffmpeg".to_string(),
            marker_db: 6.0,
            strong_db: 12.0,
        }
    }
}

/// Defaults for the Tracklist page.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TracklistConfig {
    /// Mix length per transition in bars (4 beats each).
    pub transition_bars: u32,
    /// Line format; see `tracklist::Template`.
    pub format: String,
}

impl Default for TracklistConfig {
    fn default() -> Self {
        Self {
            transition_bars: 32,
            format: crate::tracklist::DEFAULT_FORMAT.to_string(),
        }
    }
}

/// Limits for the Loudness Check verdict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoudnessConfig {
    /// A change of short-term loudness of at least this many LU within 3 seconds is a jump.
    pub jump_lu: f64,
    /// Integrated loudness below this (LUFS) gets the note "quiet".
    pub quiet_lufs: f64,
    /// Integrated loudness above this (LUFS) gets the note "very loud".
    pub loud_lufs: f64,
}

impl Default for LoudnessConfig {
    fn default() -> Self {
        Self {
            jump_lu: 6.0,
            quiet_lufs: -14.0,
            loud_lufs: -6.0,
        }
    }
}

/// Defaults for the Track Finder, Auto Sorter and Bridge Builder.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FinderConfig {
    /// BPM tolerance in percent of the current track's tempo.
    pub tolerance_pct: f64,
    /// Count half-time and double-time tracks as tempo matches.
    pub half_double: bool,
}

impl Default for FinderConfig {
    fn default() -> Self {
        Self {
            tolerance_pct: 4.0,
            half_double: true,
        }
    }
}

/// Warning limits for the Set Planner.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlannerConfig {
    /// A tempo change above this many BPM between two tracks gives a warning.
    pub max_bpm_jump: f64,
    /// An energy drop of more than this many levels gives a warning.
    pub max_energy_drop: u8,
}

impl Default for PlannerConfig {
    fn default() -> Self {
        Self {
            max_bpm_jump: 6.0,
            max_energy_drop: 2,
        }
    }
}

/// Settings for `dj check`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckConfig {
    /// MP3 files below this bit rate (kbit/s) count as low quality.
    pub min_bitrate_mp3: u32,
    /// Maximum length difference in seconds for two tracks to count as duplicates.
    pub duplicate_tolerance_s: f64,
}

impl Default for CheckConfig {
    fn default() -> Self {
        Self {
            min_bitrate_mp3: 256,
            duplicate_tolerance_s: 2.0,
        }
    }
}

/// How a cue for a role (intro, break, …) is recognized.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CueRule {
    /// Keywords in the cue name (case-insensitive).
    pub names: Vec<String>,
    /// Colors as `#RRGGBB`.
    pub colors: Vec<String>,
}

/// Settings for the Track Prep check.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrepConfig {
    pub intro: CueRule,
    #[serde(rename = "break")]
    pub break_: CueRule,
    pub drop: CueRule,
    pub outro: CueRule,
    /// Maximum RGB distance for a cue color to match.
    pub color_tolerance: f64,
}

impl Default for PrepConfig {
    fn default() -> Self {
        let rule = |names: &[&str], colors: &[&str]| CueRule {
            names: names.iter().map(|s| (*s).to_string()).collect(),
            colors: colors.iter().map(|s| (*s).to_string()).collect(),
        };
        // Colors from the rekordbox hot cue palette (green, blue, red, orange).
        // Not yet checked against a real export, see docs/DECISIONS.md.
        Self {
            intro: rule(&["intro", "start", "in", "mix in"], &["#28E214"]),
            break_: rule(&["break", "breakdown", "bd", "build"], &["#305AFF"]),
            drop: rule(&["drop", "main", "peak"], &["#E62828"]),
            outro: rule(&["outro", "end", "out", "mix out"], &["#E0641B"]),
            color_tolerance: 40.0,
        }
    }
}

impl Config {
    /// Loads the configuration. If the file does not exist, defaults apply.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).map_err(|e| Error::Read {
            path: path.to_path_buf(),
            source: e,
        })?;
        Self::from_toml(&text).map_err(|message| Error::Config {
            path: path.to_path_buf(),
            message,
        })
    }

    /// Parses the configuration from TOML text.
    pub fn from_toml(text: &str) -> std::result::Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// Example configuration with all defaults, as TOML.
    pub fn example_toml() -> String {
        toml::to_string_pretty(&Self::default()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let c = Config::from_toml("").unwrap();
        assert_eq!(c.check.min_bitrate_mp3, 256);
        assert!(c.prep.intro.names.contains(&"intro".to_string()));
        assert_eq!(c.finder.tolerance_pct, 4.0);
        assert!(c.finder.half_double);
        assert_eq!(c.planner.max_bpm_jump, 6.0);
        assert_eq!(c.planner.max_energy_drop, 2);
    }

    #[test]
    fn partial_override() {
        let c =
            Config::from_toml("[check]\nmin_bitrate_mp3 = 192\n[prep.drop]\nnames = [\"hit\"]\n")
                .unwrap();
        assert_eq!(c.check.min_bitrate_mp3, 192);
        assert_eq!(c.check.duplicate_tolerance_s, 2.0);
        assert_eq!(c.prep.drop.names, ["hit"]);
        assert!(c.prep.drop.colors.is_empty());
        assert!(!c.prep.intro.names.is_empty());
    }

    #[test]
    fn invalid() {
        assert!(Config::from_toml("[check]\nmin_bitrate_mp3 = \"high\"").is_err());
    }

    #[test]
    fn example_parses() {
        let t = Config::example_toml();
        assert!(t.contains("min_bitrate_mp3"));
        assert!(Config::from_toml(&t).is_ok());
    }

    #[test]
    fn missing_file() {
        let c = Config::load(Path::new("does-not-exist-dj.toml")).unwrap();
        assert_eq!(c.check.min_bitrate_mp3, 256);
    }
}
