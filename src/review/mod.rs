pub mod base;
pub mod compare;
pub mod correct;
pub mod flags;
pub mod git;
pub mod prepare;
pub mod written;

pub use compare::{compare, Change, Comparison, Listed};
pub use correct::{correct, Corrected, CorrectedStep, Mark, Word};
pub use flags::{check_change_map, read_check, Flag};
pub use git::{Candidate, Git, Merge, ReviewError};
pub use prepare::{
    begin, fetch_command, finish, pick, review_prompt, Begun, ChangeMapState, Target,
};
pub use written::{parse_corrections, written_corrected};
