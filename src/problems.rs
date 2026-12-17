//! What can be wrong in an `animations.json`, kept as data so Options shows it
//! in the language of the UI.

use crate::i18n::Message;
use crate::prefs::Setting;

/// Which of the two files of an assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// The one that comes with the assistant.
    Assistant,
    /// The user's, in the data folder.
    User,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub file: Which,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    // The whole file is ignored.
    Unreadable(String),
    NotJson { line: usize, column: usize },
    NotAnObject,
    Version,
    Actions,
    // Only that part is.
    UnknownField(String),
    UnknownAction(String),
    Action { name: String, why: Why },
    Settings,
    UnknownSetting(String),
    Setting(Setting),
}

/// Why one action is rejected.
#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    NotAnObject,
    Field(String),
    RowMissing,
    RowType,
    RowNumber { row: String, max: u64 },
    RowName(String),
    RowEmpty(String),
    Column { column: u64, row: String, n: usize },
    ColumnType,
    List(&'static str),
    Frame(&'static str),
    SpeedFrame(&'static str),
    MsType(&'static str),
    Ms { field: &'static str, ms: u64 },
    IntroAndFrames,
    Hold,
    NoFrames,
    Step,
    Deadzone,
}

impl Why {
    fn message(&self) -> Message {
        use crate::recipes::{MS_RANGE, STEP_RANGE};
        let m = Message::new;
        match self {
            Why::NotAnObject => m("problem.why.not_an_object"),
            Why::Field(field) => m("problem.why.field").arg("field", field),
            Why::RowMissing => m("problem.why.row_missing"),
            Why::RowType => m("problem.why.row_type"),
            Why::RowNumber { row, max } => {
                m("problem.why.row_number").arg("row", row).arg("max", max)
            }
            Why::RowName(row) => m("problem.why.row_name").arg("row", row),
            Why::RowEmpty(row) => m("problem.why.row_empty").arg("row", row),
            Why::Column { column, row, n } => m("problem.why.column")
                .arg("column", column)
                .arg("row", row)
                .arg("last", n.saturating_sub(1)),
            Why::ColumnType => m("problem.why.column_type"),
            Why::List(field) => m("problem.why.list").arg("field", field),
            Why::Frame(field) => m("problem.why.frame").arg("field", field),
            Why::SpeedFrame(field) => m("problem.why.speed_frame").arg("field", field),
            Why::MsType(field) => m("problem.why.ms_type").arg("field", field),
            Why::Ms { field, ms } => m("problem.why.ms")
                .arg("field", field)
                .arg("ms", ms)
                .arg("min", MS_RANGE.start())
                .arg("max", MS_RANGE.end()),
            Why::IntroAndFrames => m("problem.why.intro_and_frames"),
            Why::Hold => m("problem.why.hold"),
            Why::NoFrames => m("problem.why.no_frames"),
            Why::Step => m("problem.why.step")
                .arg("min", STEP_RANGE.start())
                .arg("max", STEP_RANGE.end()),
            Why::Deadzone => m("problem.why.deadzone"),
        }
    }
}

impl Problem {
    pub fn message(&self) -> Message {
        let m = Message::new;
        let what = match &self.what {
            What::Unreadable(error) => m("problem.unreadable").arg("error", error),
            What::NotJson { line, column } => m("problem.not_json")
                .arg("line", line)
                .arg("column", column),
            What::NotAnObject => m("problem.not_an_object"),
            What::Version => m("problem.version"),
            What::Actions => m("problem.actions"),
            What::UnknownField(name) => m("problem.unknown_field").arg("name", name),
            What::UnknownAction(name) => m("problem.unknown_action").arg("name", name),
            What::Action { name, why } => m("problem.action")
                .arg("name", name)
                .nested("why", why.message()),
            What::Settings => m("problem.settings"),
            What::UnknownSetting(name) => m("problem.unknown_setting").arg("name", name),
            What::Setting(setting) => m("problem.setting")
                .arg("name", setting.name())
                .nested("values", setting.values()),
        };
        m(match self.file {
            Which::Assistant => "problem.in_assistant_file",
            Which::User => "problem.in_user_file",
        })
        .nested("what", what)
    }

    pub fn text(&self) -> String {
        self.message().text()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_has_a_text_in_every_language() {
        let s = || "x".to_string();
        let whys = [
            Why::NotAnObject,
            Why::Field(s()),
            Why::RowMissing,
            Why::RowType,
            Why::RowNumber { row: s(), max: 10 },
            Why::RowName(s()),
            Why::RowEmpty(s()),
            Why::Column {
                column: 9,
                row: s(),
                n: 7,
            },
            Why::ColumnType,
            Why::List("loop"),
            Why::Frame("loop"),
            Why::SpeedFrame("loop"),
            Why::MsType("loop"),
            Why::Ms {
                field: "loop",
                ms: 1,
            },
            Why::IntroAndFrames,
            Why::Hold,
            Why::NoFrames,
            Why::Step,
            Why::Deadzone,
        ];
        let mut all = vec![
            What::Unreadable(s()),
            What::NotJson { line: 1, column: 2 },
            What::NotAnObject,
            What::Version,
            What::Actions,
            What::UnknownField(s()),
            What::UnknownAction(s()),
            What::Settings,
            What::UnknownSetting(s()),
        ];
        all.extend(Setting::ALL.map(What::Setting));
        all.extend(whys.map(|why| What::Action { name: s(), why }));
        for what in all {
            for file in [Which::Assistant, Which::User] {
                let what = what.clone();
                Problem { file, what }.message().check_in_every_language();
            }
        }
    }
}
