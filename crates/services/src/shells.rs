use std::path::Path;

const LISTED: &str = "/etc/shells";
const NIX_STORE: &str = "/nix/store";

fn listed(current: &str) -> Vec<String> {
    all(
        &std::fs::read_to_string(LISTED).unwrap_or_default(),
        current,
    )
}

fn all(file: &str, current: &str) -> Vec<String> {
    let mut shells: Vec<String> = file
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .chain([current])
        .map(str::to_owned)
        .collect();
    shells.sort();
    shells.dedup();
    shells
}

pub fn installed(current: &str) -> Vec<String> {
    let mut found = listed(current);
    found.retain(|shell| shell == current || Path::new(shell).is_file());
    one_for_each_name(found, current)
}

fn one_for_each_name(mut shells: Vec<String>, current: &str) -> Vec<String> {
    shells.sort_by_key(|shell| {
        (
            name(shell).to_owned(),
            shell != current,
            shell.starts_with(NIX_STORE),
        )
    });
    shells.dedup_by(|one, other| name(one) == name(other));
    shells
}

fn name(shell: &str) -> &str {
    shell.rsplit('/').next().unwrap_or(shell)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_shell_is_offered_once_by_name_and_the_one_in_use_or_a_lasting_path_wins() {
        let file = "# shells\n/nix/store/abc-fish/bin/fish\n/run/current-system/sw/bin/fish\n\
            /bin/sh\n/run/current-system/sw/bin/bash\n/usr/bin/bash\n";
        let offered = |current: &str| one_for_each_name(all(file, current), current);
        assert_eq!(
            offered("/usr/bin/bash"),
            [
                "/usr/bin/bash",
                "/run/current-system/sw/bin/fish",
                "/bin/sh"
            ]
        );
        assert_eq!(
            offered("/opt/zsh"),
            [
                "/run/current-system/sw/bin/bash",
                "/run/current-system/sw/bin/fish",
                "/bin/sh",
                "/opt/zsh"
            ]
        );
    }
}
