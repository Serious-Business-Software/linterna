//! The `branch` command: the replay from a file or an open session, `agent::branch::run`, and the kept branch.

use super::{Engine, error, read_replay};
use crate::branch::{BranchSpec, run};
use crate::{AgentError, ErrorCode, Progress, Response};
use std::path::Path;

impl Engine {
    /// Branches the replay at `path` (inside the root) or the recording of the open `session` (left unchanged), and
    /// with `keep` adopts the branch as a new session at `until`.
    pub(super) fn branch(
        &mut self,
        path: Option<&Path>,
        session: Option<&str>,
        spec: &BranchSpec,
        keep: bool,
        progress: &dyn Progress,
    ) -> Result<Response, AgentError> {
        if keep {
            self.room_for_session()?;
        }
        let replay = match (path, session) {
            (Some(path), None) => read_replay(&self.resolve(path)?)?,
            (None, Some(id)) => self.session(id)?.record(),
            _ => {
                let message = "branch needs exactly one of path and session".to_string();
                return Err(error(ErrorCode::BadInputs, message));
            }
        };
        let entry = self.replay_entry(&replay)?;
        let (report, branch) = run(entry, &replay, spec, progress)?;
        let response = Response::Branched {
            report,
            session: None,
        };
        Ok(match keep {
            true => self.adopt(branch, response),
            false => response,
        })
    }
}
