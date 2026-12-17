//! Detects running DAWs, which may hold plugin files open or need a rescan after installing.

use std::collections::BTreeSet;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};

enum Rule {
    Exact(&'static str),
    Prefix(&'static str),
}

/// (rule on the normalised process name, display name)
const DAWS: &[(Rule, &str)] = &[
    (Rule::Prefix("ableton live"), "Ableton Live"),
    (Rule::Exact("fl64"), "FL Studio"),
    (Rule::Exact("fl"), "FL Studio"),
    (Rule::Prefix("fl studio"), "FL Studio"),
    (Rule::Exact("osxfl"), "FL Studio"),
    (Rule::Exact("reaper"), "REAPER"),
    (Rule::Prefix("cubase"), "Cubase"),
    (Rule::Prefix("nuendo"), "Nuendo"),
    (Rule::Prefix("studio one"), "Studio One"),
    (Rule::Prefix("studioone"), "Studio One"),
    (Rule::Prefix("bitwig"), "Bitwig Studio"),
    (Rule::Prefix("logic pro"), "Logic Pro"),
    (Rule::Exact("garageband"), "GarageBand"),
    (Rule::Prefix("pro tools"), "Pro Tools"),
    (Rule::Exact("protools"), "Pro Tools"),
    (Rule::Prefix("reason"), "Reason"),
    (Rule::Prefix("ardour"), "Ardour"),
    (Rule::Exact("cakewalk"), "Cakewalk"),
    (Rule::Prefix("sonar"), "Cakewalk Sonar"),
    (Rule::Prefix("waveform"), "Waveform"),
    (Rule::Prefix("digital performer"), "Digital Performer"),
    (Rule::Prefix("mixcraft"), "Mixcraft"),
    (Rule::Exact("renoise"), "Renoise"),
    (Rule::Exact("luna"), "LUNA"),
    (Rule::Prefix("samplitude"), "Samplitude"),
    (Rule::Prefix("sequoia"), "Sequoia"),
    (Rule::Exact("audacity"), "Audacity"),
    (Rule::Prefix("mainstage"), "MainStage"),
    (Rule::Prefix("gig performer"), "Gig Performer"),
    // Linux hosts
    (Rule::Prefix("mixbus"), "Mixbus"),
    (Rule::Exact("lmms"), "LMMS"),
    (Rule::Exact("qtractor"), "Qtractor"),
    (Rule::Exact("zrythm"), "Zrythm"),
    (Rule::Prefix("carla"), "Carla"),
];

fn normalise(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    let lower = lower.strip_suffix(".exe").unwrap_or(&lower);
    let lower = lower.strip_suffix(".app").unwrap_or(lower);
    lower.to_owned()
}

/// The DAW a process name belongs to, if any.
pub fn match_daw(process_name: &str) -> Option<&'static str> {
    let name = normalise(process_name);
    DAWS.iter().find_map(|(rule, label)| {
        let hit = match rule {
            Rule::Exact(s) => name == *s,
            Rule::Prefix(s) => name.starts_with(s),
        };
        hit.then_some(*label)
    })
}

/// Names of DAWs currently running, sorted, without duplicates.
pub fn running_daws() -> Vec<String> {
    let Ok(mut sys) = System::new_with_specifics(RefreshKind::nothing()) else {
        return Vec::new();
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
    );
    let mut found = BTreeSet::new();
    for process in sys.processes().values() {
        let name = process.name().to_string_lossy();
        let exe_stem = process
            .exe()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned());
        if let Some(daw) = match_daw(&name).or_else(|| exe_stem.as_deref().and_then(match_daw)) {
            found.insert(daw.to_owned());
        }
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_common_process_names() {
        assert_eq!(match_daw("Ableton Live 12 Suite.exe"), Some("Ableton Live"));
        assert_eq!(match_daw("FL64.exe"), Some("FL Studio"));
        assert_eq!(match_daw("reaper"), Some("REAPER"));
        assert_eq!(match_daw("Cubase14.exe"), Some("Cubase"));
        assert_eq!(match_daw("Logic Pro X"), Some("Logic Pro"));
        assert_eq!(match_daw("Studio One.exe"), Some("Studio One"));
        assert_eq!(match_daw("bitwig-studio"), Some("Bitwig Studio"));
        assert_eq!(match_daw("ardour8"), Some("Ardour"));
        assert_eq!(match_daw("qtractor"), Some("Qtractor"));
        assert_eq!(match_daw("explorer.exe"), None);
        assert_eq!(match_daw("flash"), None);
    }
}
