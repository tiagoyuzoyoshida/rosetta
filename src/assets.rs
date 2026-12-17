pub const SKILL_MD: &str = include_str!("../assets/SKILL.md");
pub const FORMAT_MD: &str = include_str!("../assets/FORMAT.md");
pub const DEFAULT_ROSETTAIGNORE: &str = include_str!("../assets/default.rosettaignore");

const SPEC_INTRO: &str = "You are a coding agent working with rosetta. rosetta checks a natural-language map of this repository, kept in .rosetta/, against the code. What follows is everything you need: the procedure for writing or updating the map, its rules and examples, and the format reference. Follow it, and finish only when rosetta verify exits 0. When a person asks how the code works, use rosetta find and rosetta show.";

/// The text of `rosetta spec`: the agent intro, a blank line, the skill, and the format reference.
pub fn spec_text() -> String {
    let sep_skill = if SKILL_MD.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{SPEC_INTRO}\n\n{SKILL_MD}{sep_skill}{FORMAT_MD}")
}
